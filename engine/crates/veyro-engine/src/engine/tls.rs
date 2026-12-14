//! Discord TLS ClientHello'larini boler (S9: TTL 4 yem + 2 bayt ters bolme). Diger her sey dokunulmadan gecer.
//!
//! OPTIMIZASYON: orijinal surumde (WinDivert 1.4) her giden HTTPS veri paketi kullanici moduna geliyordu.
//! WinDivert 2.2 filtresi payload baytlarina bakabildigi icin artik yalnizca ClientHello'lar gelir:
//! video, indirme, oyun trafigi VEYRO'ya hic ugramaz.

use super::{Handler, Io};
use crate::sync::LockExt;
use crate::windivert::Address;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, AtomicBool, AtomicU64, AtomicU8, Ordering::*};
use std::sync::{Arc, Mutex};
use veyro_core::discord::{is_discord, DiscordIps, SplitTracker};
use veyro_core::split::{self, FakeMode};
use veyro_core::tls::{self, HelloKind};
use veyro_core::{packet, sample};

pub const FILTER_NARROW: &str = "outbound and !loopback and (tcp.DstPort == 443 or tcp.DstPort == 2053 or tcp.DstPort == 2083 or tcp.DstPort == 2087 or tcp.DstPort == 2096 or tcp.DstPort == 8443) and tcp.PayloadLength > 5 \
    and tcp.Payload[0] == 0x16 and tcp.Payload[1] == 0x03 and tcp.Payload[5] == 0x01";
pub const FILTER_WIDE: &str = "outbound and !loopback and (tcp.DstPort == 443 or tcp.DstPort == 2053 or tcp.DstPort == 2083 or tcp.DstPort == 2087 or tcp.DstPort == 2096 or tcp.DstPort == 8443) and tcp.PayloadLength > 0";

#[derive(Default)]
pub struct TlsStats {
    pub hellos: AtomicU64,
    pub splits: AtomicU64,
    pub send_failures: AtomicU64,
    /// Discord adresine giden ama bolunemeyen (SNI'siz) ClientHello.
    pub discord_missed: AtomicU64,
    /// Genis filtre kipinde, sunucu yanitinin dolayli kaniti (orijinal yontem).
    pub answered_indirect: AtomicU64,
    pub first_split_ms: AtomicU64,
    pub last_discord_hello_ms: AtomicU64,
    pub first_split_sni: Mutex<Option<String>>,
}

/// Discord'un 443 disinda kullandigi TLS portlari (ses sinyali). Cogu hatta engelli degildir; bu yuzden once yalnizca
/// izlenir. Bir el sikisma kesilir veya yanitsiz kalirsa oturum boyunca bu portlar da 443 gibi korunur.
#[derive(Default)]
pub struct ExtraPorts {
    pub tracker: SplitTracker,
    protect: AtomicBool,
}

impl ExtraPorts {
    pub fn protected(&self) -> bool {
        self.protect.load(Relaxed)
    }
    pub fn protect(&self, why: &str) {
        if !self.protect.swap(true, Relaxed) {
            crate::log::warn(format!("Ses sunucusu bağlantısı {why}; bu bağlantılar da korunmaya başladı."));
        }
    }
}

pub struct TlsHandler {
    pub extra: Arc<ExtraPorts>,
    pub stats: TlsStats,
    pub strategy: AtomicU8,
    pub fake_ttl_override: u8,
    pub ips: Arc<DiscordIps>,
    pub tracker: Arc<SplitTracker>,
    fake_hello: Vec<u8>,
    /// Yontem sinamasi icin acilan baglantilarimiz: (istemci portu, sunucu IP'si) -> (yontem, uygulandi mi). Sayac
    /// sifirken kilide hic bakilmaz.
    probes: Mutex<HashMap<(u16, u32), (u8, bool)>>,
    probe_count: AtomicUsize,
    scratch: Mutex<Scratch>,
}

struct Scratch {
    a: Vec<u8>,
    b: Vec<u8>,
    c: Vec<u8>,
    d: Vec<u8>,
    fake: Vec<u8>,
}

impl TlsHandler {
    pub fn new(strategy: u8, fake_ttl_override: u8, ips: Arc<DiscordIps>, tracker: Arc<SplitTracker>) -> Self {
        TlsHandler {
            extra: Arc::default(),
            stats: TlsStats::default(),
            strategy: AtomicU8::new(strategy),
            fake_ttl_override,
            ips,
            tracker,
            probes: Mutex::default(),
            probe_count: AtomicUsize::new(0),
            fake_hello: sample::client_hello(Some("www.microsoft.com"), 200),
            scratch: Mutex::new(Scratch { a: vec![0; 65535], b: vec![0; 65535], c: vec![0; 65535], d: vec![0; 65535], fake: vec![0; 65535] }),
        }
    }

    pub fn strategy(&self) -> &'static split::Strategy {
        split::strategy(self.strategy.load(Relaxed)).unwrap_or(&split::STRATEGIES[split::DEFAULT_STRATEGY as usize])
    }

    pub fn set_strategy(&self, id: u8) {
        if self.strategy.swap(id, Relaxed) != id {
            self.tracker.clear();
        }
    }

    pub fn register_probe(&self, key: (u16, u32), id: u8) {
        let mut m = self.probes.locked();
        m.insert(key, (id, false));
        self.probe_count.store(m.len(), SeqCst);
    }
    /// Kaydi siler; `true`: ClientHello motordan gecti ve denenen yontem tam olarak uygulandi.
    pub fn unregister_probe(&self, key: (u16, u32)) -> bool {
        let mut m = self.probes.locked();
        let r = m.remove(&key);
        self.probe_count.store(m.len(), SeqCst);
        r.is_some_and(|(_, applied)| applied)
    }
    #[cfg(test)]
    pub fn registered_probes(&self) -> usize {
        self.probe_count.load(SeqCst)
    }
    fn probe_strategy(&self, key: (u16, u32)) -> Option<&'static split::Strategy> {
        if self.probe_count.load(SeqCst) == 0 {
            return None;
        }
        self.probes.locked().get(&key).and_then(|(id, _)| split::strategy(*id))
    }

    fn send_fake(&self, io: &Io, pkt: &[u8], p: &packet::PacketInfo, s: &split::Strategy, addr: &Address, buf: &mut [u8]) {
        let n = split::build_fake(pkt, p, &self.fake_hello, s.fake == FakeMode::OldSeq, buf);
        if n == 0 {
            return;
        }
        let fake = &mut buf[..n];
        if s.fake == FakeMode::LowTtl {
            let ttl = if self.fake_ttl_override > 0 { self.fake_ttl_override } else { s.fake_ttl };
            split::set_ttl(fake, p, ttl); // ISS icinde (DPI'da) olur, sunucuya varmaz
        }
        let mut a = *addr;
        io.api.calc_checksums(fake, &mut a);
        if s.fake == FakeMode::BadChecksum {
            split::corrupt_tcp_checksum(fake, p);
        }
        io.api.send_raw(io.h, fake, &a);
    }
}

#[derive(PartialEq, Eq)]
enum Sent {
    Split,
    /// Yontem geregi bolunmeden.
    Whole,
    CouldNotSplit,
    Failed,
}

/// SNI'nin payload icindeki yeri (yoksa bos).
fn hello_range(h: &tls::Hello) -> std::ops::Range<usize> {
    if h.kind == HelloKind::Sni { h.sni_offset..h.sni_offset + h.sni.len() } else { 0..0 }
}

impl TlsHandler {
    /// ClientHello'yu verilen yontemle gonderir. Hata olursa ozgun paket gider.
    fn emit(&self, io: &Io, pkt: &[u8], p: &packet::PacketInfo, sni: &std::ops::Range<usize>, s: &split::Strategy, addr: &Address) -> Sent {
        if s.no_split {
            io.pass(pkt, addr);
            return Sent::Whole;
        }

        let have_sni = sni.len() >= 2;
        let sni_mid = sni.start + sni.len() / 2;
        let first = if s.sni_split && have_sni { sni_mid } else { s.first_at };

        let mut guard = self.scratch.locked();
        let sc = &mut *guard;
        let Some((la, lb)) = split::split_at(pkt, p, first, &mut sc.a, &mut sc.b) else {
            io.pass(pkt, addr);
            return Sent::CouldNotSplit;
        };
        // Bolunmus parcalar sirayla (ters stratejide sondan basa) gonderilir.
        let mut segs: [(u8, usize); 3] = [(0, la), (1, lb), (0, 0)];
        let mut n = 2;
        if s.three_way && have_sni && sni_mid > first {
            let second = sni_mid - first;
            if let Some(pb) = packet::parse(&sc.b[..lb]) {
                if let Some((lc, ld)) = split::split_at(&sc.b[..lb], &pb, second, &mut sc.c, &mut sc.d) {
                    segs = [(0, la), (2, lc), (3, ld)];
                    n = 3;
                }
            }
        }
        if s.fake != FakeMode::None {
            let mut fake = std::mem::take(&mut sc.fake);
            self.send_fake(io, pkt, p, s, addr, &mut fake);
            sc.fake = fake;
        }
        for i in 0..n {
            let (which, l) = segs[if s.reverse { n - 1 - i } else { i }];
            if i > 0 && s.delay_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(s.delay_ms as u64));
            }
            let buf = match which {
                0 => &mut sc.a[..l],
                1 => &mut sc.b[..l],
                2 => &mut sc.c[..l],
                _ => &mut sc.d[..l],
            };
            let mut a = *addr;
            if !io.send(buf, &mut a) {
                // Akista bosluk kalmasin: orijinal segment gonderilir (giden parcalarla ayni veri, TCP bunu yok sayar).
                drop(guard);
                io.pass(pkt, addr);
                return Sent::Failed;
            }
        }
        Sent::Split
    }
}

impl Handler for TlsHandler {
    fn name(&self) -> &'static str {
        "TLS"
    }
    fn filters(&self) -> (&'static str, Option<&'static str>) {
        (FILTER_NARROW, Some(FILTER_WIDE))
    }

    fn on_packet(&self, io: &Io, pkt: &mut [u8], addr: &mut Address) {
        let Some(p) = packet::parse(pkt) else { return io.pass(pkt, addr) };
        if !p.is_tcp() || p.payload_len <= split::FRAGMENT_SIZE {
            return io.pass(pkt, addr);
        }
        let payload = p.payload(pkt);
        let hello = tls::inspect(payload);
        if hello.kind == HelloKind::NotHello {
            io.pass(pkt, addr); // once ilet: olcum asla trafigi geciktirmez
            // Yalnizca genis filtre kipinde gelir: sunucu yanitladiktan sonra gonderilen kayit = yanitlandi.
            if p.version == 4 && tls::is_post_hello_record(payload) && self.tracker.resolve((p.dst_v4(pkt), p.dst_port), p.src_port).is_some() {
                self.stats.answered_indirect.fetch_add(1, Relaxed);
            }
            return;
        }
        // Kendi sinamamiz: denenen yontemle gider, kullanicinin sayaclarina ve olcumune karismaz.
        let key = (p.src_port, if p.version == 4 { p.dst_v4(pkt) } else { 0 });
        if let Some(s) = self.probe_strategy(key) {
            let applied = matches!(self.emit(io, pkt, &p, &hello_range(&hello), s, addr), Sent::Split | Sent::Whole);
            if let Some(v) = self.probes.locked().get_mut(&key) {
                v.1 = applied;
            }
            return;
        }
        self.stats.hellos.fetch_add(1, Relaxed);
        let dst = p.dst_v4(pkt);
        let discord_ip = p.version == 4 && self.ips.contains(dst);
        let do_split = match hello.kind {
            HelloKind::Sni => is_discord(hello.sni),
            HelloKind::Truncated => discord_ip,
            _ => false,
        };
        let now = crate::clock::now_ms();
        if crate::log::tracing() && (do_split || discord_ip) {
            let what = match hello.kind {
                HelloKind::Sni => hello.sni_string().unwrap_or_default(),
                HelloKind::Truncated => "(SNI sonraki segmentte)".into(),
                _ => "(SNI yok)".into(),
            };
            crate::log::trace(format!(
                "HELLO {what} -> {}:{} port {} {} B: {}",
                std::net::Ipv4Addr::from(dst),
                p.dst_port,
                p.src_port,
                p.payload_len,
                if do_split { "bölünüyor" } else { "BÖLÜNMEDİ" }
            ));
        } else if crate::log::tracing() && hello.kind == HelloKind::Truncated {
            crate::log::trace(format!("HELLO (SNI sonraki segmentte) -> {}:{} bilinmeyen IP, bölünmedi", std::net::Ipv4Addr::from(dst), p.dst_port));
        }
        if do_split {
            self.stats.last_discord_hello_ms.store(now, Relaxed);
        } else if hello.kind == HelloKind::NoSni && discord_ip {
            self.stats.discord_missed.fetch_add(1, Relaxed);
        }
        if !do_split {
            return io.pass(pkt, addr);
        }
        if p.dst_port != 443 && !self.extra.protected() {
            if p.version == 4 {
                self.extra.tracker.mark((dst, p.dst_port), p.src_port, now);
            }
            return io.pass(pkt, addr);
        }
        let s = self.strategy();
        let sni_text = if self.stats.splits.load(Relaxed) == 0 { hello.sni_string() } else { None };
        let sent = self.emit(io, pkt, &p, &hello_range(&hello), s, addr);
        match sent {
            Sent::Failed => {
                self.stats.send_failures.fetch_add(1, Relaxed);
                return;
            }
            Sent::CouldNotSplit => {
                self.stats.discord_missed.fetch_add(1, Relaxed);
                return;
            }
            Sent::Whole | Sent::Split => {}
        }
        if p.version == 4 {
            self.tracker.mark((dst, p.dst_port), p.src_port, now);
        }
        if sent == Sent::Split && self.stats.splits.fetch_add(1, Relaxed) == 0 {
            self.stats.first_split_ms.store(now.max(1), Relaxed);
            *self.stats.first_split_sni.locked() = Some(sni_text.unwrap_or_else(|| "(SNI sonraki segmentte)".into()));
        }
    }
}
