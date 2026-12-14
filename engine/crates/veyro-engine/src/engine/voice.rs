//! Sesli odaya giriste Discord'un ilk UDP istegi ("adresim ne?", 74 bayt) yanitsiz kalirsa Discord 1 sn bekleyip yeniden
//! sorar; kayip surerse giris 1-4 sn uzar. Bu motor istegi yalnizca DINLER (geciktirmez, degistirmez) ve suresini olcer.
//! DENEYSEL (`--voice-assist`, varsayilan kapali): yanit gelmezse ayni kucuk istegi daha erken yineler. Yararli oldugu
//! olcumle gosterilmeden varsayilan yapilmaz. Ses paketlerine hic bakilmaz: filtre yalnizca bu istek ve yanitini gecirir.

use super::{Handler, Io, Shared};
use crate::sync::{LockExt, Pulse};
use crate::windivert::Address;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use veyro_core::packet;

/// Istek: tur 0x0001, uzunluk 70; yanit: tur 0x0002, uzunluk 70. Enjekte edilmis kopyalar (impostor) haric.
pub const FILTER: &str = "!loopback and !impostor and udp.PayloadLength == 74 and udp.Payload[0] == 0 and udp.Payload[2] == 0 \
    and udp.Payload[3] == 70 and ((outbound and udp.Payload[1] == 1) or (inbound and udp.Payload[1] == 2))";

/// Discord'un SON isteginden sonra kopyalarin zamani (ms). Discord'un kendisi ~1000 ms'de yineler, o zaman sayac bastan baslar.
pub const RESEND_AT_MS: [u64; 2] = [300, 600];
/// Yanitsiz istek en cok bu kadar izlenir.
const FORGET: Duration = Duration::from_secs(3);
const MAX_TRACKED: usize = 64;
/// Bu sureden uzun suren ilk yanit gunluge yazilir.
const SLOW_MS: u128 = 300;

#[derive(Default)]
pub struct VoiceStats {
    /// Sesli oda girisleri (farkli istemci portu) ve yanit alanlar.
    pub joins: AtomicU64,
    pub answered: AtomicU64,
    /// Ilk yanit SLOW_MS'den gec gelenler; bunlardan kopya gonderilmis olanlar.
    pub slow: AtomicU64,
    pub slow_resent: AtomicU64,
    pub copies: AtomicU64,
}

struct Probe {
    pkt: Vec<u8>,
    addr: Address,
    shared: Arc<Shared>,
    first: Instant,
    /// Discord'un son istegi ve ondan sonra gonderilen kopya sayisi.
    last: Instant,
    step: usize,
    requests: u32,
    copies: u32,
}

impl Probe {
    fn due(&self) -> Instant {
        self.last + RESEND_AT_MS.get(self.step).map_or(FORGET, |ms| Duration::from_millis(*ms))
    }
}

#[derive(Default)]
struct Table {
    /// Anahtar: istemci portu + sunucu IP'si + sunucu portu.
    probes: HashMap<(u16, u32, u16), Probe>,
    worker: bool,
}

#[derive(Default)]
struct Inner {
    stats: VoiceStats,
    table: Mutex<Table>,
    wake: Pulse,
    assist: bool,
}

pub struct VoiceHandler {
    inner: Arc<Inner>,
    shared: Mutex<Option<Arc<Shared>>>,
}

impl VoiceHandler {
    /// `assist` kapaliyken yalnizca olcer.
    pub fn new(assist: bool) -> Self {
        VoiceHandler { inner: Arc::new(Inner { assist, ..Default::default() }), shared: Mutex::new(None) }
    }
    pub fn stats(&self) -> &VoiceStats {
        &self.inner.stats
    }
}

impl Inner {
    /// Zamani gelen kopyalari gonderir. Izlenecek istek kalmayinca thread kapanir.
    fn work(&self) {
        loop {
            let seen = self.wake.current();
            let now = Instant::now();
            let mut send = Vec::new();
            let next = {
                let mut t = self.table.locked();
                t.probes.retain(|_, p| now < p.last + FORGET);
                // Deneysel ozellik kapaliyken `step` bastan sondadir: kopya hazirlanmaz, yalnizca unutma suresi beklenir.
                for (key, p) in t.probes.iter_mut().filter(|(_, p)| p.step < RESEND_AT_MS.len() && p.due() <= now) {
                    p.step += 1;
                    let mut pkt = p.pkt.clone();
                    let id = packet::be16(&pkt, 4).wrapping_add(p.step as u16 + p.copies as u16); // ayni paketin tekrari sanilmasin
                    packet::put16(&mut pkt, 4, id);
                    send.push((*key, pkt, p.addr, p.shared.clone()));
                }
                if t.probes.is_empty() {
                    t.worker = false;
                    return;
                }
                t.probes.values().map(Probe::due).min()
            };
            for (key, mut pkt, mut addr, shared) in send {
                // Yanit bu arada gelmis olabilir: kilit altinda bak, gonderilebildiyse say.
                let mut t = self.table.locked();
                let Some(p) = t.probes.get_mut(&key) else { continue };
                if shared.send_from_other_thread(&mut pkt, &mut addr) {
                    p.copies += 1;
                    self.stats.copies.fetch_add(1, Relaxed);
                }
            }
            self.wake.wait_change(seen, next.map(|t| t.saturating_duration_since(Instant::now())));
        }
    }

    fn first_step(&self) -> usize {
        if self.assist { 0 } else { RESEND_AT_MS.len() }
    }

    fn request(self: &Arc<Self>, key: (u16, u32, u16), pkt: &[u8], addr: &Address, shared: Arc<Shared>) {
        let now = Instant::now();
        let mut t = self.table.locked();
        if let Some(p) = t.probes.get_mut(&key) {
            (p.last, p.step) = (now, self.first_step());
            p.requests += 1;
        } else if t.probes.len() < MAX_TRACKED {
            self.stats.joins.fetch_add(1, Relaxed);
            t.probes.insert(key, Probe { pkt: pkt.to_vec(), addr: *addr, shared, first: now, last: now, step: self.first_step(), requests: 1, copies: 0 });
        } else {
            return;
        }
        if !t.worker {
            let me = self.clone();
            t.worker = std::thread::Builder::new().name("VX-Ses".into()).spawn(move || me.work()).is_ok();
            if !t.worker {
                t.probes.clear(); // yineleme yapilamiyor; Discord'un kendi yinelemesi gecerli
            }
        }
        drop(t);
        self.wake.bump();
    }

    fn response(&self, key: (u16, u32, u16)) {
        let Some(p) = self.table.locked().probes.remove(&key) else { return }; // ikinci yanit: zaten sayildi
        self.wake.bump();
        let ms = p.first.elapsed().as_millis();
        self.stats.answered.fetch_add(1, Relaxed);
        if ms > SLOW_MS {
            self.stats.slow.fetch_add(1, Relaxed);
            if p.copies > 0 {
                self.stats.slow_resent.fetch_add(1, Relaxed);
            }
            crate::log::event(&format!("SES ilk yanit {ms} ms (Discord istegi {}, erken yineleme {})", p.requests, p.copies));
        }
        if crate::log::tracing() {
            crate::log::trace(format!("SES  ilk yanıt {ms} ms (Discord isteği {}, erken yineleme {})", p.requests, p.copies));
        }
    }
}

impl Handler for VoiceHandler {
    fn name(&self) -> &'static str {
        "Ses"
    }
    fn filters(&self) -> (&'static str, Option<&'static str>) {
        (FILTER, None)
    }
    fn flags(&self) -> u64 {
        crate::windivert::FLAG_SNIFF
    }
    fn on_open(&self, shared: &Arc<Shared>) {
        *self.shared.locked() = Some(shared.clone());
    }
    fn on_packet(&self, _io: &Io, pkt: &mut [u8], addr: &mut Address) {
        let Some(p) = packet::parse(pkt) else { return };
        if !p.is_udp() || p.version != 4 || p.payload_len != 74 {
            return;
        }
        match (addr.outbound(), p.payload(pkt)) {
            (true, [0, 1, 0, 70, ..]) => {
                if let Some(s) = self.shared.locked().clone() {
                    self.inner.request((p.src_port, p.dst_v4(pkt), p.dst_port), pkt, addr, s);
                }
            }
            (false, [0, 2, 0, 70, ..]) => self.inner.response((p.dst_port, p.src_v4(pkt), p.src_port)),
            _ => {}
        }
    }
}
