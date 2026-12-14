//! Discord DNS sorgularini hosts dosyasina yazmadan bellekte cevaplar. Diger tum DNS sorgulari dokunulmadan gecer.
//! AAAA/HTTPS sorgularina bos cevap: istemci IPv4 kullanir. Diske hicbir sey yazilmaz.

use super::{Handler, Io, Shared};
use crate::doh::{Pending, Resolver};
use crate::sync::LockExt;
use crate::windivert::Address;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use veyro_core::discord::{is_discord_str, is_voice_host, static_fallback};
use veyro_core::{dns, packet};

pub const FILTER: &str = "outbound and !loopback and udp.DstPort == 53";

/// Bilinmeyen bir ad icin DoH'u en fazla bu kadar bekle, sonra yedek ver (Windows ~1 sn'de yeniden sorar).
pub const ANSWER_DEADLINE: Duration = Duration::from_millis(700);
/// Yedek adresi olmayan ses sunucusu: biraz daha bekle, sonra sorguyu normal DNS'e birak.
pub const NO_FALLBACK_DEADLINE: Duration = Duration::from_millis(1500);

/// Ayni anda DoH cevabi bekleyebilecek sorgu sayisi. Asilirsa yeni sorgu bekletilmez (yedek adres veya normal DNS).
pub const MAX_WAITING: usize = 256;
/// Gunluge yazilacak "Yavas DNS" satiri siniri.
const MAX_SLOW_LINES: u64 = 15;

#[derive(Default)]
pub struct DnsStats {
    pub answered: AtomicU64,
    pub passed: AtomicU64,
    pub slow: AtomicU64,
    pub max_ms: AtomicU64,
    pub deadline_fallbacks: AtomicU64,
    pub voice_queries: AtomicU64,
    /// Cevap uretilemeyip degistirilmeden normal DNS'e birakilan Discord sorgulari.
    pub returned: AtomicU64,
    pub first_answer_ms: AtomicU64,
    pub first_answer_name: Mutex<Option<String>>,
}

struct Ctx {
    pkt: Vec<u8>,
    p: packet::PacketInfo,
    q: dns::Query,
    addr: Address,
    start_ms: u64,
}

struct Waiting {
    ctx: Ctx,
    pending: Arc<Pending>,
    deadline: Instant,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Queue {
    items: Vec<Waiting>,
    /// Bekleyen thread calisiyor mu? Is bitince kapanir, gerekince yeniden acilir.
    worker: bool,
    /// Bekleyen thread'in kuyruktan alip henuz sonuclandirmadigi sorgular.
    finishing: usize,
    closed: bool,
}

struct Inner {
    stats: Arc<DnsStats>,
    resolver: Arc<Resolver>,
    queue: Mutex<Queue>,
    finished: Condvar,
    slow_lines: AtomicU64,
}

pub struct DnsHandler {
    pub stats: Arc<DnsStats>,
    inner: Arc<Inner>,
    shared: Mutex<Option<Arc<Shared>>>,
}

impl DnsHandler {
    pub fn new(resolver: Arc<Resolver>) -> Self {
        let stats = Arc::new(DnsStats::default());
        let inner = Inner { stats: stats.clone(), resolver, queue: Mutex::default(), finished: Condvar::new(), slow_lines: AtomicU64::new(0) };
        DnsHandler { stats, inner: Arc::new(inner), shared: Mutex::new(None) }
    }

    /// Bekleyen sorgulari normal DNS'e birakir ve yenilerini bekletmez. Donunce hicbir sorgu ortada degildir; bu yuzden
    /// motor kapanmadan ONCE cagrilir.
    pub fn close(&self) {
        let items = {
            let mut q = self.inner.queue.locked();
            q.closed = true;
            std::mem::take(&mut q.items)
        };
        for w in items {
            self.inner.give_back(&w.ctx, &w.shared);
        }
        self.inner.resolver.done.bump();
        let q = self.inner.queue.locked();
        drop(self.inner.finished.wait_timeout_while(q, Duration::from_secs(1), |q| q.finishing > 0));
    }

    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        self.inner.queue.locked().items.len()
    }
}

/// Cevabi olusturup gelen paket olarak enjekte eder. `false`: cevap gitmedi, ozgun sorgu geri verilmeli.
fn respond(send: &dyn Fn(&mut [u8], &mut Address) -> bool, stats: &DnsStats, c: &Ctx, ips: &[Ipv4Addr]) -> bool {
    let mut out = [0u8; 600];
    let payload = c.p.payload(&c.pkt);
    let mut msg = [0u8; 512];
    let n = dns::build_response(payload, &c.q, ips, 60, &mut msg);
    if n == 0 {
        return false;
    }
    let m = dns::build_udp_response(&c.pkt, &c.p, &msg[..n], &mut out);
    if m == 0 {
        return false;
    }
    let mut addr = c.addr;
    addr.set_outbound(false); // cevap GELEN paket olarak enjekte edilir
    if !send(&mut out[..m], &mut addr) {
        return false;
    }
    if stats.answered.fetch_add(1, Relaxed) == 0 {
        stats.first_answer_ms.store(crate::clock::now_ms().max(1), Relaxed);
        *stats.first_answer_name.locked() = Some(c.q.name.clone());
    }
    true
}

impl Inner {
    fn give_back(&self, c: &Ctx, shared: &Shared) {
        self.stats.returned.fetch_add(1, Relaxed);
        shared.reinject_from_other_thread(&c.pkt, &c.addr);
        if crate::log::tracing() {
            crate::log::trace(format!("DNS  {} -> normal DNS'e bırakıldı ({} ms)", c.q.name, crate::clock::now_ms().saturating_sub(c.start_ms)));
        }
    }

    /// Sonuc geldi (`Some`) veya sure doldu (`None`): cevapla; cevaplanamiyorsa ozgun sorguyu geri ver.
    fn finish(&self, w: Waiting, result: Option<Vec<Ipv4Addr>>) {
        let c = &w.ctx;
        let (ips, in_time) = match result {
            Some(ips) if !ips.is_empty() => (Some(ips), true),
            _ => (self.resolver.fallback(&c.q.name), false),
        };
        let Some(ips) = ips else {
            // Ses sunucusu ve DoH'a ulasilamadi: yanlis adres vermek yerine sorguyu normal DNS'e birak.
            self.give_back(c, &w.shared);
            crate::log::warn(format!("Ses sunucusu {} DoH ile çözülemedi; sorgu normal DNS'e bırakıldı.", c.q.name));
            return;
        };
        if !in_time {
            self.stats.deadline_fallbacks.fetch_add(1, Relaxed);
        }
        if !respond(&|b, a| w.shared.send_from_other_thread(b, a), &self.stats, c, &ips) {
            return self.give_back(c, &w.shared);
        }
        let ms = crate::clock::now_ms().saturating_sub(c.start_ms);
        if crate::log::tracing() {
            crate::log::trace(format!("DNS  {} -> {ips:?} ({}, {ms} ms)", c.q.name, if in_time { "DoH" } else { "DoH gecikti, yedek" }));
        }
        self.stats.max_ms.fetch_max(ms, Relaxed);
        if ms > 300 {
            self.stats.slow.fetch_add(1, Relaxed);
            if self.slow_lines.fetch_add(1, Relaxed) < MAX_SLOW_LINES {
                crate::log::warn(format!("Yavaş DNS: {} {ms} ms ({})", c.q.name, if in_time { "DoH" } else { "DoH gecikti, yedek IP verildi" }));
            }
        }
    }

    /// Tek bekleyen thread: herhangi bir DoH sonucu gelince veya en yakin sure dolunca uyanir. Kuyruk bosalinca kapanir.
    fn wait_loop(&self) {
        loop {
            let seen = self.resolver.done.current();
            let now = Instant::now();
            let mut ready = Vec::new();
            let next = {
                let mut q = self.queue.locked();
                let mut i = 0;
                while i < q.items.len() {
                    let r = q.items[i].pending.get();
                    if r.is_some() || q.items[i].deadline <= now {
                        ready.push((q.items.swap_remove(i), r));
                    } else {
                        i += 1;
                    }
                }
                if q.items.is_empty() && ready.is_empty() {
                    q.worker = false;
                    return;
                }
                q.finishing = ready.len();
                q.items.iter().map(|w| w.deadline).min()
            };
            if ready.is_empty() {
                self.resolver.done.wait_change(seen, next.map(|t| t.saturating_duration_since(now)));
            }
            for (w, r) in ready {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.finish(w, r)));
                self.queue.locked().finishing -= 1;
                self.finished.notify_all();
            }
        }
    }

    /// Kuyruga alir. Alinamazsa (dolu, kapali, thread acilamiyor) sorguyu geri dondurur: cagiran hemen cevaplar.
    fn enqueue(self: &Arc<Self>, w: Waiting) -> Result<(), Waiting> {
        let mut q = self.queue.locked();
        if q.closed || q.items.len() >= MAX_WAITING {
            return Err(w);
        }
        if !q.worker {
            let me = self.clone();
            if std::thread::Builder::new().name("VX-DNS-wait".into()).spawn(move || me.wait_loop()).is_err() {
                return Err(w);
            }
            q.worker = true;
        }
        q.items.push(w);
        drop(q);
        self.resolver.done.bump();
        Ok(())
    }
}

impl Handler for DnsHandler {
    fn name(&self) -> &'static str {
        "DNS"
    }
    fn filters(&self) -> (&'static str, Option<&'static str>) {
        (FILTER, None)
    }
    fn on_open(&self, shared: &Arc<Shared>) {
        *self.shared.locked() = Some(shared.clone());
    }

    fn on_packet(&self, io: &Io, pkt: &mut [u8], addr: &mut Address) {
        let pass = |pkt: &[u8], addr: &Address| {
            self.stats.passed.fetch_add(1, Relaxed);
            io.pass(pkt, addr)
        };
        let Some(p) = packet::parse(pkt) else { return pass(pkt, addr) };
        if !p.is_udp() || p.dst_port != 53 || p.is_loopback_dst(pkt) {
            return pass(pkt, addr);
        }
        let Some(q) = dns::parse_query(p.payload(pkt)) else { return pass(pkt, addr) };
        if !is_discord_str(&q.name) || !matches!(q.qtype, dns::TYPE_A | dns::TYPE_AAAA | dns::TYPE_HTTPS) {
            return pass(pkt, addr);
        }
        // Discord sorgusu: cevabi biz veririz. Cevap gonderilemezse ozgun sorgu degistirilmeden yoluna devam eder.
        let ctx = Ctx { pkt: pkt.to_vec(), p, q, addr: *addr, start_ms: crate::clock::now_ms() };
        let answer = |c: &Ctx, ips: &[Ipv4Addr]| {
            if !respond(&|b, a| io.send(b, a), &self.stats, c, ips) {
                self.stats.returned.fetch_add(1, Relaxed);
                io.pass(&c.pkt, &c.addr);
            }
        };
        if ctx.q.qtype != dns::TYPE_A {
            return answer(&ctx, &[]);
        }
        // Discord etkin: birkac saniye sonra yeni bir ad (ses sunucusu) sorulabilir, DoH baglantilari hazir olsun.
        self.inner.resolver.keep_warm();
        let voice = is_voice_host(&ctx.q.name);
        if let Some(ips) = self.inner.resolver.cached(&ctx.q.name) {
            if !ips.is_empty() || !voice {
                if crate::log::tracing() {
                    crate::log::trace(format!("DNS  {} -> {ips:?} (önbellek, 0 ms)", ctx.q.name));
                }
                return answer(&ctx, &ips);
            }
        }

        // Onbellekte yok: DoH'u bekle (motor thread'i bloklanmaz).
        if voice {
            self.stats.voice_queries.fetch_add(1, Relaxed);
        }
        let Some(shared) = self.shared.locked().clone() else { return pass(&ctx.pkt, &ctx.addr) };
        let pending = self.inner.resolver.resolve(&ctx.q.name, crate::doh::HEDGE_INTERACTIVE);
        let deadline = Instant::now() + if static_fallback(&ctx.q.name).is_some() { ANSWER_DEADLINE } else { NO_FALLBACK_DEADLINE };
        if let Err(w) = self.inner.enqueue(Waiting { ctx, pending, deadline, shared }) {
            match self.inner.resolver.fallback(&w.ctx.q.name) {
                Some(ips) => answer(&w.ctx, &ips),
                None => {
                    self.stats.returned.fetch_add(1, Relaxed);
                    io.pass(&w.ctx.pkt, &w.ctx.addr);
                }
            }
        }
    }
}
