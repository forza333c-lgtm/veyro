//! Motorlari baslatir/durdurur, sayaclari toplar, saglik izler ve cikista sistemi temiz birakir.

use crate::doh::Resolver;
use crate::engine::dns::DnsHandler;
use crate::engine::outcome::OutcomeHandler;
use crate::engine::tls::TlsHandler;
use crate::engine::voice::VoiceHandler;
use crate::engine::{Engine, QuicBlock};
use crate::log;
use crate::tuner::{MethodStatus, Tuner, Why};
use crate::sys::netwatch::{self, NetEvent, NetGate};
use crate::sync::{LockExt, StopSignal};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use veyro_core::discord::{DiscordIps, SplitTracker, PREFETCH};
use veyro_core::health::{self, Finding, Input, Level};
use veyro_core::split;

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub no_dns: bool,
    /// DENEYSEL, varsayilan kapali: sesli odaya giristeki yanitsiz ilk istegi erken yinele. Kapaliyken yalnizca olculur.
    pub voice_assist: bool,
    /// DENEYSEL, varsayilan kapali: Discord'un QUIC (HTTP/3) yolunu engelleme. Yalnizca olcum icin.
    pub allow_quic: bool,
    pub log_file: bool,
    pub start_discord: bool,
    pub strategy: Option<u8>,
    pub fake_ttl: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Driver {
    Off,
    Starting,
    Active,
    CoolingDown,
    Failing,
}

impl Driver {
    pub fn text(&self) -> &'static str {
        match self {
            Driver::Off => "kapalı",
            Driver::Starting => "başlatılıyor",
            Driver::Active => "aktif",
            Driver::CoolingDown => "bekliyor",
            Driver::Failing => "açılamıyor",
        }
    }
}

/// Pencerenin okudugu anlik durum (yalnizca pencere gorunurken saniyede bir).
#[derive(Clone, Debug)]
pub struct Status {
    pub active: bool,
    pub driver: Driver,
    pub dns_active: bool,
    pub dns_answers: u64,
    pub doh_answers: u64,
    pub doh_fallbacks: u64,
    pub protected: u64,
    pub answered: u64,
    pub resets: u64,
    pub unanswered: u64,
    pub health: Level,
    pub strategy: &'static str,
    pub method: MethodStatus,
    pub last_check: String,
    pub last_recovery: String,
    pub problems: u32,
    pub recoveries_ok: u32,
    pub recoveries_tried: u32,
    pub uptime: Duration,
    pub findings: Vec<Finding>,
    pub last_error: Option<String>,
    pub network_up: bool,
    pub narrow_filter: bool,
}

pub const OUTCOME_TIMEOUT_MS: u64 = 5000;
pub const CHECK_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct HealthState {
    level: Option<Level>,
    findings: Vec<Finding>,
    last_check: String,
    last_recovery: String,
    problems: u32,
    recoveries_ok: u32,
    recoveries_tried: u32,
    seen: std::collections::HashMap<health::FaultKind, u32>,
    prev: Counters,
    window: health::HandshakeWindow,
    switches: u32,
    /// Sonraki saglik denetiminde biriken baglanti sonuclarini sayma (ag degisti).
    discard: bool,
    restarts_prev: u32,
    baseline_mb: Option<u64>,
    forced_releases: Vec<Instant>,
    last_refresh: Option<Instant>,
}

#[derive(Clone, Copy, Default)]
struct Counters {
    answered: u64,
    reset: u64,
    unanswered: u64,
    dns: u64,
    slow: u64,
    doh_ok: u64,
    doh_fb: u64,
}

pub struct Service {
    opt: Options,
    started: Instant,
    pub resolver: Arc<Resolver>,
    ips: Arc<DiscordIps>,
    tracker: Arc<SplitTracker>,
    tls: Arc<TlsHandler>,
    outcome: Arc<OutcomeHandler>,
    dns: Option<Arc<DnsHandler>>,
    voice: Arc<VoiceHandler>,
    pub tuner: Arc<Tuner>,
    engines: Mutex<Vec<Arc<Engine>>>,
    tls_engine: Mutex<Option<Arc<Engine>>>,
    outcome_engine: Mutex<Option<Arc<Engine>>>,
    dns_engine: Mutex<Option<Arc<Engine>>>,
    unanswered: AtomicU64,
    stopped: StopSignal,
    network_up: AtomicBool,
    health: Mutex<HealthState>,
}

fn cache_path() -> std::path::PathBuf {
    log::data_dir().join("dns-cache.json")
}

impl Service {
    pub fn new(opt: Options) -> Arc<Self> {
        let ips = Arc::new(DiscordIps::default());
        let tracker = Arc::new(SplitTracker::default());
        let resolver = Resolver::new(ips.clone());
        let strategy = opt.strategy.filter(|s| split::strategy(*s).is_some()).unwrap_or(split::DEFAULT_STRATEGY);
        let tls = Arc::new(TlsHandler::new(strategy, opt.fake_ttl, ips.clone(), tracker.clone()));
        let outcome = Arc::new(OutcomeHandler { stats: Default::default(), tracker: tracker.clone(), extra: tls.extra.clone() });
        let dns = (!opt.no_dns).then(|| Arc::new(DnsHandler::new(resolver.clone())));
        let voice = Arc::new(VoiceHandler::new(opt.voice_assist));
        let tuner = Tuner::new(tls.clone(), resolver.clone(), Some(log::data_dir().join("strategy.json")));
        // Once bu bilgisayarda en son calisan yontemle basla; elle secim varsa o kalir.
        match (opt.strategy, tuner.load()) {
            (Some(_), _) => tuner.set_manual(Some(strategy)),
            (None, Some(id)) => tls.set_strategy(id),
            _ => {}
        }
        Arc::new(Service {
            opt,
            voice,
            tuner,
            started: Instant::now(),
            resolver,
            ips,
            tracker,
            tls,
            outcome,
            dns,
            engines: Mutex::new(Vec::new()),
            tls_engine: Mutex::new(None),
            outcome_engine: Mutex::new(None),
            dns_engine: Mutex::new(None),
            unanswered: AtomicU64::new(0),
            stopped: StopSignal::default(),
            network_up: AtomicBool::new(true),
            health: Mutex::new(HealthState { last_check: "-".into(), last_recovery: "yok".into(), ..Default::default() }),
        })
    }

    pub fn is_active(&self) -> bool {
        !self.stopped.is_set() && self.tls_engine.locked().as_ref().is_some_and(|e| e.shared.running.load(Relaxed))
    }

    pub fn start(self: &Arc<Self>) {
        let t0 = Instant::now();
        let discord_was_running = crate::sys::discord_running();
        if crate::sys::hosts::has_block() {
            log::warn("Windows'un hosts dosyasında eski UPT'den kalan Discord kayıtları var; Discord'u bozabilir. VEYRO bu dosyaya dokunmaz, UPT'yi kaldırın.");
        }

        // 1) Motorlar HEMEN: ag hazir olmasa bile (otomatik baslatma) Discord'un ilk paketleri korunur.
        log::info(format!("DPI stratejisi: {}", self.tls.strategy().name));
        let tls = Engine::start(self.tls.clone());
        let outcome = Engine::start(self.outcome.clone());
        let mut all = vec![tls.clone(), outcome.clone(), Engine::start(self.voice.clone())];
        if self.opt.allow_quic {
            log::event("DENEY: QUIC engeli kapali");
        } else {
            all.push(Engine::start(Arc::new(QuicBlock)));
        }
        netwatch::start();
        if let Some(d) = &self.dns {
            let e = Engine::start(d.clone());
            *self.dns_engine.locked() = Some(e.clone());
            all.push(e);
        }
        *self.tls_engine.locked() = Some(tls.clone());
        self.tuner.attach(tls.shared.clone());
        *self.outcome_engine.locked() = Some(outcome);
        *self.engines.locked() = all;

        // 2) Onceki oturumun adresleri: ilk sorgular aninda cevaplanir.
        let loaded = self.resolver.load_cache(&cache_path());
        if loaded > 0 {
            log::info(format!("Önceki oturumdan {loaded} Discord adresi yüklendi."));
        }

        // 3) Ag varsa simdi on-cozumle; yoksa ag izleyici gelince yapar.
        let up = crate::sys::network_up();
        self.network_up.store(up, Relaxed);
        if up {
            self.tuner.request(Why::Start);
            self.prefetch_async(false);
        } else {
            log::warn("Ağ henüz hazır değil (Windows açılışı). Motorlar hazır; DNS-over-HTTPS ağ gelince başlatılacak.");
        }

        // 4) TLS (ve DNS) gercekten yonlendirene kadar bekle (en fazla 5 sn), sonra Windows DNS onbellegini temizle.
        let ready = || tls.shared.running.load(Relaxed) && self.dns_engine.locked().as_ref().map_or(true, |d| d.shared.running.load(Relaxed));
        while !ready() && t0.elapsed() < Duration::from_secs(5) && !self.stopped.is_set() {
            std::thread::sleep(Duration::from_millis(5));
        }
        crate::sys::flush_dns();
        if !tls.shared.running.load(Relaxed) {
            log::error(format!("Başlatılamadı: {}", tls.shared.last_error().unwrap_or_else(|| "bilinmeyen".into())));
        } else {
            log::ok(format!("VEYRO hazır ({} ms).", t0.elapsed().as_millis()));
            if discord_was_running {
                log::warn("Discord VEYRO'dan önce açılmış; ilk bağlantıları gecikebilir. Discord'u tepsiden kapatıp yeniden açın.");
            } else if self.opt.start_discord && crate::sys::start_discord() {
                log::ok("Discord başlatılıyor.");
            } else {
                log::ok("Discord'u şimdi açabilirsiniz.");
            }
        }
        log::event(&format!("VEYRO basladi. Strateji: {}", self.tls.strategy().name));
        let me = self.clone();
        std::thread::Builder::new().name("VX-Status".into()).spawn(move || me.status_loop()).ok();
    }

    fn prefetch_async(self: &Arc<Self>, after_network_back: bool) {
        let me = self.clone();
        std::thread::Builder::new()
            .name("VX-Prefetch".into())
            .spawn(move || {
                let t = Instant::now();
                me.resolver.warm();
                let pend = me.resolver.prefetch(PREFETCH);
                for p in pend {
                    p.wait(Duration::from_secs(4));
                }
                if me.stopped.is_set() {
                    return; // durdurulan servis, yenisinin yazdigi dosyayi ezmesin
                }
                me.resolver.save_cache(&cache_path());
                let ok = me.resolver.doh_answers.load(Relaxed);
                if ok > 0 {
                    log::info(format!("DNS-over-HTTPS hazır: {} Discord adresi önbellekte ({} ms){}.", me.resolver.cache_len(), t.elapsed().as_millis(), if after_network_back { ", ağ geri geldi" } else { "" }));
                } else {
                    log::warn(format!("DNS-over-HTTPS'e ulaşılamadı ({}); yedek IP tablosu kullanılıyor.", me.resolver.last_error.locked().clone().unwrap_or_default()));
                }
            })
            .ok();
    }

    fn status_loop(self: Arc<Self>) {
        let mut first_dns = false;
        let mut first_tls = false;
        let mut last_rst = 0u64;
        let mut rst_lines = 0;
        let mut last_warm = Instant::now();
        let mut last_check = Instant::now() - CHECK_EVERY;
        let mut net = NetGate::new(self.network_up.load(Relaxed), netwatch::changes().current(), Instant::now(), SystemTime::now());
        // Discord "patlamalari": 15 sn sessizlikten sonra baslayan ilk 20 sn ozeti.
        let mut last_splits = 0u64;
        let mut last_activity: Option<Instant> = None;
        let mut burst: Option<(Instant, [u64; 6])> = None;
        let mut burst_no = 0;
        loop {
            let now_ms = crate::clock::now_ms();
            let expired = self.tracker.sweep(now_ms, OUTCOME_TIMEOUT_MS);
            if expired > 0 {
                self.unanswered.fetch_add(expired, Relaxed);
            }

            // Ag izleme: kapali->acik gecisinde yedek kayitlari sil, isit, yeniden on-cozumle, DNS onbellegini temizle.
            let up = crate::sys::network_up();
            self.network_up.store(up, Relaxed);
            let event = net.step(up, netwatch::changes().current(), Instant::now(), SystemTime::now());
            // Ek portlarda yanitsiz kalan el sikisma engel belirtisidir (bkz. ExtraPorts); ag kopuk veya yeni degismisse degil.
            // Olcum motoru calismiyorsa veya yalnizca RST goruyorsa (genis filtre) "yanitsiz" bilgisi guvenilmezdir.
            let sees_answers = self.outcome_engine.locked().as_ref().is_some_and(|e| e.shared.running.load(Relaxed) && e.shared.filter_note.locked().is_none());
            if self.tls.extra.tracker.sweep(now_ms, OUTCOME_TIMEOUT_MS) > 0 && sees_answers && up && net.stable_for(OUTCOME_TIMEOUT_MS + 1000) {
                self.tls.extra.protect("yanıtsız");
            }
            match event {
                Some(NetEvent::Refresh) => {
                    let purged = self.resolver.purge_fallbacks();
                    log::ok(format!("Ağ bağlantısı yenilendi; Discord adresleri tazeleniyor{}.", if purged > 0 { format!(" ({purged} yedek kayıt silindi)") } else { String::new() }));
                    crate::sys::flush_dns();
                    self.resolver.reconnect();
                    self.prefetch_async(true);
                    self.tracker.clear();
                    self.health.locked().discard = true;
                    self.tuner.request(Why::Network);
                    last_warm = Instant::now();
                }
                Some(NetEvent::Down) => {
                    self.tracker.clear(); // kopan baglantilar yontemin hatasi degildir
                    self.health.locked().discard = true;
                    log::warn("Ağ bağlantısı kesildi; bağlantı dönünce devam edilecek.")
                }
                None => {}
            }

            // DoH baglantilarini canli tut: yalnizca Discord son 10 dk icinde etkinse, 2 dk'da bir (bosta baglanti siniri 3 dk).
            let last_hello = self.tls.stats.last_discord_hello_ms.load(Relaxed);
            if up && last_hello > 0 && now_ms.saturating_sub(last_hello) < 600_000 && last_warm.elapsed() > Duration::from_secs(120) {
                self.resolver.warm();
                last_warm = Instant::now();
            }

            if !first_dns {
                if let Some(d) = &self.dns {
                    let at = d.stats.first_answer_ms.load(Relaxed);
                    if at > 0 {
                        first_dns = true;
                        log::ok(format!("İlk Discord DNS yanıtı: {} (+{at} ms)", d.stats.first_answer_name.locked().clone().unwrap_or_default()));
                    }
                }
            }
            if !first_tls {
                let at = self.tls.stats.first_split_ms.load(Relaxed);
                if at > 0 {
                    first_tls = true;
                    log::ok(format!("İlk Discord bağlantısı korundu: {} (+{at} ms)", self.tls.stats.first_split_sni.locked().clone().unwrap_or_default()));
                }
            }
            let rst = self.outcome.stats.handshake_resets.load(Relaxed);
            if rst > last_rst && rst_lines < 20 {
                rst_lines += 1;
                log::info(format!("Discord bağlantısı kesildi (RST, ClientHello'dan {} ms sonra) x{} - toplam {rst}", self.outcome.stats.last_reset_delay_ms.load(Relaxed), rst - last_rst));
            }
            last_rst = rst;

            let splits = self.tls.stats.splits.load(Relaxed);
            let ans = self.answered();
            let un = self.unanswered.load(Relaxed);
            let dns_n = self.dns.as_ref().map_or(0, |d| d.stats.answered.load(Relaxed));
            if splits != last_splits {
                if burst.is_none() && last_activity.map_or(true, |t| t.elapsed() > Duration::from_secs(15)) {
                    burst_no += 1;
                    burst = Some((Instant::now(), [last_splits, rst, ans, un, dns_n, self.tls.stats.discord_missed.load(Relaxed)]));
                }
                last_activity = Some(Instant::now());
                last_splits = splits;
            }
            if let Some((t, b)) = burst {
                if t.elapsed() >= Duration::from_secs(20) {
                    let (n, r, a, u, d, m) = (splits - b[0], rst - b[1], ans - b[2], un - b[3], dns_n - b[4], self.tls.stats.discord_missed.load(Relaxed) - b[5]);
                    let pending = n.saturating_sub(a + r + u);
                    let line = format!(
                        "Discord #{burst_no} (ilk 20 sn): {n} bağlantı korundu -> sunucu yanıtladı {a}/{n}, el sıkışmada kesilen {r}/{n}, yanıtsız {u}/{n}{}, bölünemeyen: {m} | DNS: {}",
                        if pending > 0 { format!(", sonuç bekleyen {pending}") } else { String::new() },
                        if self.dns.is_none() { "kapalı".to_string() } else if d == 0 { "sorgu gelmedi (Windows önbelleği kullanıldı)".into() } else { format!("{d} yanıt") }
                    );
                    if m > 0 || health::handshake_level(a + r + u, r + u) != Level::Iyi {
                        log::warn(line.clone());
                    } else if r > 0 || u > 0 {
                        log::info(line.clone());
                    } else {
                        log::ok(line.clone());
                    }
                    log::event(&line);
                    burst = None;
                }
            }

            if last_check.elapsed() >= CHECK_EVERY {
                last_check = Instant::now();
                self.check_health(up);
            }
            // En cok 1 sn bekle; ag degisimi ve durdurma aninda uyandirir.
            // Bayrak once okunur: durdurma sinyali az once ag degisimi sanilip tuketilmis olabilir.
            if !self.stopped.is_set() {
                netwatch::changes().wait_change(net.seen(), Some(net.wait(Instant::now())));
            }
            if self.stopped.is_set() {
                return;
            }
        }
    }

    fn answered(&self) -> u64 {
        self.outcome.stats.answered.load(Relaxed) + self.tls.stats.answered_indirect.load(Relaxed)
    }

    fn check_health(&self, network_up: bool) {
        let tls = self.tls_engine.locked().clone();
        let Some(tls) = tls else { return };
        let engines = self.engines.locked().clone();
        let mut h = self.health.locked();
        let c = Counters {
            answered: self.answered(),
            reset: self.outcome.stats.handshake_resets.load(Relaxed),
            unanswered: self.unanswered.load(Relaxed),
            dns: self.dns.as_ref().map_or(0, |d| d.stats.answered.load(Relaxed)),
            slow: self.dns.as_ref().map_or(0, |d| d.stats.slow.load(Relaxed)),
            doh_ok: self.resolver.doh_answers.load(Relaxed),
            doh_fb: self.resolver.fallback_answers.load(Relaxed),
        };
        let p = h.prev;
        let restarts: u32 = engines.iter().map(|e| e.shared.restarts.load(Relaxed)).sum();
        let mb = crate::sys::private_mb();
        let base = *h.baseline_mb.get_or_insert(mb);
        let outcome_running = self.outcome_engine.locked().as_ref().is_some_and(|e| e.shared.running.load(Relaxed));
        let switches = self.tuner.switches.load(SeqCst);
        if (switches != h.switches) | std::mem::take(&mut h.discard) {
            // Yontem veya ag degisti: bu aradaki sonuclar kismen eski duruma ait, kimsenin karnesine yazilmaz.
            h.switches = switches;
            h.window.clear();
        } else {
            let delta = [c.answered - p.answered, c.reset - p.reset, c.unanswered - p.unanswered];
            self.tuner.live(switches, delta[0], delta[1] + delta[2]);
            h.window.push(crate::clock::now_ms(), delta[0], delta[1], delta[2]);
        }
        let (hs_answered, hs_reset, hs_unanswered) = h.window.sum();
        let input = Input {
            network_up,
            tls_running: tls.shared.running.load(Relaxed),
            tls_cooling_down: tls.shared.cooling_down.load(Relaxed),
            tls_open_failures: tls.shared.open_failures.load(Relaxed),
            tls_error: tls.shared.last_error(),
            tls_busy_ms: tls.shared.busy_ms(),
            engine_restarts_delta: restarts.saturating_sub(h.restarts_prev),
            outcome_sniffer_running: outcome_running,
            dns_answers: c.dns - p.dns,
            dns_slow: c.slow - p.slow,
            doh_ok: c.doh_ok - p.doh_ok,
            doh_fallbacks: c.doh_fb - p.doh_fb,
            hs_answered,
            hs_reset,
            hs_unanswered,
            private_mb: mb,
            private_mb_growth: mb.saturating_sub(base),
        };
        h.prev = c;
        h.restarts_prev = restarts;
        let found = health::evaluate(&input);

        // Ard arda 2 kontrolde gorulen bulgu onaylanir.
        let kinds: Vec<_> = found.iter().map(|f| f.kind).collect();
        h.seen.retain(|k, _| kinds.contains(k));
        let mut confirmed = Vec::new();
        for f in found {
            let n = {
                let e = h.seen.entry(f.kind).or_insert(0);
                *e += 1;
                *e
            };
            if n == 2 {
                h.problems += 1;
                log::event(&format!("SORUN [{}] {}", f.component, f.message));
            }
            if n >= 2 || f.level == Level::Kritik && f.kind == health::FaultKind::DriverOpenFailed {
                confirmed.push(f);
            }
        }

        // Sinirli kurtarmalar: takilan paket yolu (saatte en cok 3), DoH erisilemez (dakikada en cok 1).
        for f in &confirmed {
            match f.kind {
                // Discord baglantilari kesiliyor: yontem denetlenir, gerekirse degistirilir (dakikada en cok bir).
                health::FaultKind::IspReset | health::FaultKind::NoServerAnswer => self.tuner.request(Why::LiveFailures),
                health::FaultKind::PacketPathStuck => {
                    h.forced_releases.retain(|t| t.elapsed() < Duration::from_secs(3600));
                    if h.forced_releases.len() < 3 {
                        h.forced_releases.push(Instant::now());
                        h.recoveries_tried += 1;
                        tls.shared.force_release();
                        h.recoveries_ok += 1;
                        h.last_recovery = format!("{} paket yolu serbest bırakıldı", log::local_time().0);
                        log::warn("TLS paket yolu takıldı; sürücü bırakılıp yeniden açılıyor.");
                    }
                }
                health::FaultKind::DohUnreachable => {
                    if h.last_refresh.map_or(true, |t| t.elapsed() > Duration::from_secs(60)) {
                        h.last_refresh = Some(Instant::now());
                        h.recoveries_tried += 1;
                        self.resolver.purge_fallbacks();
                        self.resolver.prefetch(&PREFETCH[..4]);
                        h.last_recovery = format!("{} DNS adresleri yenilendi", log::local_time().0);
                    }
                }
                _ => {}
            }
        }
        if h.recoveries_tried > h.recoveries_ok && self.resolver.doh_answers.load(Relaxed) > c.doh_ok {
            h.recoveries_ok = h.recoveries_tried;
        }
        h.level = Some(health::overall(&confirmed));
        h.findings = confirmed;
        h.last_check = log::local_time().0;
    }

    pub fn status(&self) -> Status {
        let tls = self.tls_engine.locked().clone();
        let h = self.health.locked();
        let driver = match &tls {
            None => Driver::Off,
            Some(e) if e.shared.cooling_down.load(Relaxed) => Driver::CoolingDown,
            Some(e) if e.shared.running.load(Relaxed) => Driver::Active,
            Some(e) if e.shared.open_failures.load(Relaxed) > 0 => Driver::Failing,
            Some(_) => Driver::Starting,
        };
        let dns_active = self.dns_engine.locked().as_ref().is_some_and(|e| e.shared.running.load(Relaxed));
        Status {
            active: self.is_active(),
            driver,
            dns_active,
            dns_answers: self.dns.as_ref().map_or(0, |d| d.stats.answered.load(Relaxed)),
            doh_answers: self.resolver.doh_answers.load(Relaxed),
            doh_fallbacks: self.resolver.fallback_answers.load(Relaxed),
            protected: self.tls.stats.splits.load(Relaxed),
            answered: self.answered(),
            resets: self.outcome.stats.handshake_resets.load(Relaxed),
            unanswered: self.unanswered.load(Relaxed),
            health: h.level.unwrap_or(Level::Iyi),
            strategy: self.tls.strategy().name,
            method: self.tuner.status(),
            last_check: h.last_check.clone(),
            last_recovery: h.last_recovery.clone(),
            problems: h.problems,
            recoveries_ok: h.recoveries_ok,
            recoveries_tried: h.recoveries_tried,
            uptime: self.started.elapsed(),
            findings: h.findings.clone(),
            last_error: tls.as_ref().and_then(|e| e.shared.last_error()),
            network_up: self.network_up.load(Relaxed),
            narrow_filter: tls.as_ref().is_some_and(|e| e.shared.filter_note.locked().is_none()),
        }
    }

    /// Idempotent ve hizli (< ~1 sn): tanitcilari kapatir (trafik hemen normal akar), DNS onbellegini temizler.
    pub fn stop(&self) {
        if self.stopped.is_set() {
            return;
        }
        self.stopped.set();
        self.tuner.stop();
        netwatch::changes().bump(); // durum dongusunu uyandir
        // Once bekleyen DNS sorgulari geri verilir (tanitici hala acikken), sonra tum motorlar birlikte durdurulur.
        if let Some(d) = &self.dns {
            d.close();
        }
        let engines = std::mem::take(&mut *self.engines.locked());
        for e in &engines {
            e.signal_stop();
        }
        for e in engines {
            if !e.stop(Duration::from_millis(1500)) {
                log::warn(format!("{} motoru süresinde kapanmadı; arka planda kapatılmaya devam ediliyor.", e.shared.name));
                // Sahipsiz birakilirsa tanitici ve thread surec boyunca acik kalabilirdi.
                std::thread::Builder::new().name("VX-Kapat".into()).spawn(move || while !e.stop(Duration::from_secs(2)) { std::thread::sleep(Duration::from_secs(1)) }).ok();
            }
        }
        crate::sys::flush_dns();
        self.resolver.save_cache(&cache_path());
        self.resolver.close();
        let v = self.voice.stats();
        if v.joins.load(Relaxed) > 0 {
            let line = format!(
                "Ses girişleri: {} (yanıt {}), geç ilk yanıt {} (erken yinelemeli {}), yineleme {}",
                v.joins.load(Relaxed),
                v.answered.load(Relaxed),
                v.slow.load(Relaxed),
                v.slow_resent.load(Relaxed),
                v.copies.load(Relaxed)
            );
            log::event(&line);
            log::info(line);
        }
        let h = self.health.locked();
        if let Some(d) = &self.dns {
            log::info(format!(
                "Oturum özeti: DNS {} yanıt (en yavaş {} ms, >300 ms: {}, DoH gecikti: {}, ses sunucusu sorgusu: {}) | DoH {}, yedek {} | TLS {} bölündü, bölünemeyen {}",
                d.stats.answered.load(Relaxed),
                d.stats.max_ms.load(Relaxed),
                d.stats.slow.load(Relaxed),
                d.stats.deadline_fallbacks.load(Relaxed),
                d.stats.voice_queries.load(Relaxed),
                self.resolver.doh_answers.load(Relaxed),
                self.resolver.fallback_answers.load(Relaxed),
                self.tls.stats.splits.load(Relaxed),
                self.tls.stats.discord_missed.load(Relaxed),
            ));
        }
        log::info(format!(
            "El sıkışma sonucu (oturum): {} | sağlık sorunu {}, kurtarma {}/{}",
            health::handshakes_text(self.answered(), self.outcome.stats.handshake_resets.load(Relaxed), self.unanswered.load(Relaxed), self.tracker.len() as u64),
            h.problems,
            h.recoveries_ok,
            h.recoveries_tried
        ));
        let _ = self.ips.len();
        log::info("VEYRO durduruldu. Sistemde kalıcı değişiklik bırakılmadı.");
    }
}
