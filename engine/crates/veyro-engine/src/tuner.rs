//! Otomatik yontem seciminin ag tarafi. VEYRO'nun kendisi Discord sunucusuna kisa sinama baglantilari acar (hesap, istek
//! veya veri yok; yalnizca TLS'in ilk mesaji). Bu baglantilar kendi motorumuzdan gecer ve her biri denenen yontemle
//! gonderilir; kullanicinin o anki Discord trafigi mevcut yontemle surer.

use crate::doh::Resolver;
use crate::engine::tls::TlsHandler;
use crate::log;
use crate::sync::{LockExt, StopSignal};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use veyro_core::split::STRATEGIES;
use crate::engine::Shared;
use veyro_core::tune::{self, Memory, Probe, Verdict};

const HOST: &str = "discord.com";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(2500);
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1800);
/// Bazi engeller kesilen bir baglantidan sonra ayni hedefi kisa sure kapali tutar: sinamalar arasi bosluk.
const PAUSE_AFTER_BLOCK: Duration = Duration::from_millis(250);
/// Yeni bir denetim (ve celiski sayimi) icin gereken yeni kesilme sayisi.
const MIN_NEW_FAILURES: u64 = 3;
/// Canli baglanti hatalari en cok bu siklikta yeni bir denetim baslatir.
const LIVE_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Start,
    Network,
    /// Discord baglantilari kesiliyor veya yanitsiz kaliyor.
    LiveFailures,
    /// Kullanici tum yontemleri sinamak istedi (yontem degistirmez, yalnizca sonuc gosterir).
    Test,
}

/// Kullanicinin istedigi sinamada yontem basina baglanti.
pub const TEST_PROBES: u8 = 4;

#[derive(Default)]
struct State {
    pending: Option<Why>,
    worker: bool,
    last_live: Option<Instant>,
    good: Vec<u8>,
    memory: Memory,
    /// Yontemi kullanici secti: otomatik degistirilmez.
    manual: bool,
    /// Ag veya secim degistikce artar; eski kosulda baslayan denetim sonuc uygulayamaz.
    epoch: u64,
    /// Son denetimden beri kesilen gercek baglanti: ayni kesinti iki kez sayilmasin.
    new_failures: u64,
    /// Ag gecidinin donanim adresi (yalnizca bellekte): ayni agin kisa kopmasi ile baska aga gecisi ayirir.
    gateway: Option<u64>,
    testing: bool,
    report: [Option<u8>; STRATEGIES.len()],
}

/// Tek sinama baglantisi: (yontem, hedef, buyuk mesaj mi). Testler agsiz bir islev verir.
type Dial = Box<dyn Fn(&TlsHandler, u8, SocketAddr, bool) -> Probe + Send + Sync>;

pub struct Tuner {
    dial: Dial,
    tls: Arc<TlsHandler>,
    resolver: Arc<Resolver>,
    stop: StopSignal,
    state: Mutex<State>,
    failures: AtomicU32,
    n: AtomicU32,
    file: Option<PathBuf>,
    engine: Mutex<Option<Arc<Shared>>>,
    /// Yontem her degistiginde artar.
    pub switches: AtomicU32,
}

/// Arayuzun gosterecegi durum.
#[derive(Clone, Debug, Default)]
pub struct MethodStatus {
    pub auto: bool,
    pub current: u8,
    pub testing: bool,
    /// Yontem basina son sinamada gecen baglanti sayisi (`TEST_PROBES` uzerinden).
    pub report: [Option<u8>; STRATEGIES.len()],
}

impl Tuner {
    pub fn new(tls: Arc<TlsHandler>, resolver: Arc<Resolver>, file: Option<PathBuf>) -> Arc<Self> {
        Self::with_dial(tls, resolver, file, Box::new(probe_once))
    }

    fn with_dial(tls: Arc<TlsHandler>, resolver: Arc<Resolver>, file: Option<PathBuf>, dial: Dial) -> Arc<Self> {
        Arc::new(Tuner { dial, tls, resolver, stop: StopSignal::default(), state: Mutex::default(), failures: AtomicU32::new(0), n: AtomicU32::new(0), file, engine: Mutex::new(None), switches: AtomicU32::new(0) })
    }

    /// Bu bilgisayarda en son calisan yontemler (ilk = en son). Dosya kullanici tarafindan yazilabilir: yalnizca gecerli
    /// kimlikler alinir.
    pub fn load(&self) -> Option<u8> {
        let text = std::fs::read_to_string(self.file.as_ref()?).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let mut good: Vec<u8> = Vec::new();
        for id in v.get("calisan")?.as_array()?.iter().take(4).filter_map(|x| x.as_u64()) {
            if (id as usize) < STRATEGIES.len() && !good.contains(&(id as u8)) {
                good.push(id as u8);
            }
        }
        let first = good.first().copied();
        self.state.locked().good = good;
        first
    }

    fn save(&self, good: &[u8]) {
        if let Some(f) = &self.file {
            let tmp = f.with_extension("tmp");
            if std::fs::write(&tmp, serde_json::json!({ "calisan": good }).to_string()).is_ok() {
                let _ = std::fs::rename(&tmp, f);
            }
        }
    }

    /// Sinamalar ancak bu motor calisirken anlamlidir.
    pub fn attach(&self, engine: Arc<Shared>) {
        *self.engine.locked() = Some(engine);
    }

    fn engine_running(&self) -> bool {
        self.engine.locked().as_ref().is_some_and(|e| e.running.load(SeqCst))
    }

    /// `Some`: kullanicinin sectigi yontem, oldugu gibi kalir. `None`: otomatik.
    pub fn set_manual(self: &Arc<Self>, id: Option<u8>) {
        {
            let mut s = self.state.locked();
            s.manual = id.is_some();
            s.epoch += 1;
            if let Some(id) = id {
                self.apply(id);
            }
        }
        if id.is_none() {
            self.request(Why::Start);
        }
    }

    /// Yalnizca `state` kilidi altinda cagrilir: kullanicinin secimi ile otomatik karar birbirini ezemez.
    fn apply(&self, id: u8) {
        if self.tls.strategy().id != id {
            self.tls.set_strategy(id);
            self.switches.fetch_add(1, SeqCst);
        }
    }

    pub fn status(&self) -> MethodStatus {
        let s = self.state.locked();
        MethodStatus { auto: !s.manual, current: self.tls.strategy().id, testing: s.testing, report: s.report }
    }

    /// Gercek Discord baglantilarinin sonuclari (kullanilan yontemin karnesi).
    /// `switches`: sonuclar toplanirken gorulen degisim sayaci; o arada yontem degistiyse sonuc kimseye yazilmaz.
    pub fn live(&self, switches: u32, ok: u64, failed: u64) {
        if ok + failed > 0 {
            let mut s = self.state.locked();
            if self.switches.load(SeqCst) != switches {
                return;
            }
            s.new_failures += failed;
            s.memory.live(self.tls.strategy().id, ok, failed);
        }
    }

    /// Denetim ister; hemen doner. Surmekte olan denetim varsa bittikten sonra bir kez daha yapilir.
    pub fn request(self: &Arc<Self>, why: Why) {
        let mut s = self.state.locked();
        if self.stop.is_set() || s.manual && why != Why::Test || why == Why::LiveFailures && s.last_live.is_some_and(|t| t.elapsed() < LIVE_EVERY) {
            return;
        }
        if why == Why::LiveFailures {
            if s.new_failures < MIN_NEW_FAILURES {
                return;
            }
            (s.last_live, s.new_failures) = (Some(Instant::now()), 0);
        }
        if why == Why::Network {
            (s.epoch, s.new_failures) = (s.epoch + 1, 0);
        }
        if why == Why::Test {
            if s.testing {
                return;
            }
            (s.testing, s.report) = (true, Default::default());
        }
        // Kullanicinin istegi bekleyen otomatik denetimin yerine gecer; tersi olmaz.
        if s.pending != Some(Why::Test) {
            s.pending = Some(why);
        }
        if !s.worker {
            let me = self.clone();
            s.worker = std::thread::Builder::new().name("VX-Yontem".into()).spawn(move || me.work()).is_ok();
            if !s.worker {
                (s.pending, s.testing) = (None, false);
            }
        }
    }

    pub fn stop(&self) {
        self.stop.set();
    }

    fn work(&self) {
        loop {
            let why = {
                let mut s = self.state.locked();
                match s.pending.take() {
                    Some(w) if !self.stop.is_set() => w,
                    _ => {
                        s.worker = false;
                        return;
                    }
                }
            };
            if why == Why::Test {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.test_all()));
                self.state.locked().testing = false;
                continue;
            }
            let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.check(why))).unwrap_or(Verdict::Cancelled);
            if v == Verdict::NoneWorks {
                // Hicbiri calismadi: araligi artirarak yeniden dene; ag degisirse bekleme kisalir.
                let until = Instant::now() + Duration::from_secs(tune::retry_after_secs(self.failures.load(Relaxed)));
                while Instant::now() < until && !self.stop.wait(Duration::from_secs(2)) {
                    let s = self.state.locked();
                    if s.manual || matches!(s.pending, Some(Why::Network | Why::Test | Why::Start)) {
                        break;
                    }
                }
                let mut s = self.state.locked();
                if !s.manual {
                    s.pending.get_or_insert(why);
                }
            }
        }
    }

    /// Motor acilana kadar bekler (en cok 10 sn). Kapaliyken sinama hep "engelli" gorunurdu.
    fn wait_engine(&self) -> bool {
        let t = Instant::now();
        while !self.engine_running() {
            if t.elapsed() > Duration::from_secs(10) || self.stop.wait(Duration::from_millis(50)) {
                return false;
            }
        }
        true
    }

    fn test_all(&self) {
        if !self.wait_engine() {
            return;
        }
        let ips = self.targets();
        for s in &STRATEGIES {
            let mut pass = 0;
            for _ in 0..TEST_PROBES {
                match self.probe(s.id, &ips) {
                    Some(Probe::Pass) => pass += 1,
                    Some(_) => {}
                    None => return,
                }
            }
            self.state.locked().report[s.id as usize] = Some(pass);
        }
        log::event(&format!("YONTEM sinamasi (kullanici): {:?}", self.state.locked().report));
    }

    fn check(&self, why: Why) -> Verdict {
        if !self.wait_engine() {
            return Verdict::Offline;
        }
        let current = self.tls.strategy().id;
        let (cands, epoch) = {
            let gateway = if why == Why::LiveFailures { None } else { crate::sys::gateway_mac() };
            let mut s = self.state.locked();
            if gateway.is_some() && gateway != s.gateway {
                if s.gateway.is_some() {
                    s.memory.forget_network();
                }
                s.gateway = gateway;
            }
            (s.memory.candidates(current, &s.good), s.epoch)
        };
        let ips = self.targets();
        let t = Instant::now();
        let before = self.n.load(Relaxed);
        let valid = || {
            let s = self.state.locked();
            !s.manual && s.epoch == epoch && !self.stop.is_set()
        };
        let auto = |id: u8| if valid() { self.probe(id, &ips) } else { None };
        let mut v = tune::tune(current, &cands, auto);
        // Sinama geciyor ama gercek baglantilar kesiliyorsa (tekrarlanirsa) bu yontemde kalinmaz.
        if why == Why::LiveFailures && v == Verdict::Keep && self.state.locked().memory.contradiction(current) {
            v = tune::search(&cands, &mut |id| auto(id)).unwrap_or(Verdict::Cancelled);
        }
        if v == Verdict::NoneWorks {
            // Aday kalmadi: gercek kullanimda belirgin daha iyi calismis bir yontem varsa ona don.
            let mut s = self.state.locked();
            let best = s.memory.best(current);
            s.memory.forgive();
            if best != current {
                v = Verdict::Switch(best);
            }
        }
        let n = self.n.load(Relaxed) - before;
        log::event(&format!("YONTEM denetimi ({why:?}): S{current} -> {v:?}, {n} sinama, {} ms", t.elapsed().as_millis()));
        match v {
            Verdict::Keep | Verdict::Switch(_) => {
                let id = if let Verdict::Switch(id) = v { id } else { current };
                let mut s = self.state.locked();
                if s.manual || s.epoch != epoch || self.stop.is_set() {
                    return Verdict::Cancelled; // bu arada kullanici secti, ag degisti veya kapaniyor
                }
                self.failures.store(0, Relaxed);
                if id != current {
                    self.apply(id);
                    log::ok(format!("Kullanılan yöntem bu internette çalışmıyordu; çalışan yönteme geçildi: {}.", self.tls.strategy().name));
                }
                if s.good.first() != Some(&id) {
                    tune::remember(&mut s.good, id);
                    let good = s.good.clone();
                    drop(s);
                    self.save(&good);
                }
            }
            Verdict::NoneWorks => {
                self.failures.fetch_add(1, Relaxed);
                log::warn("Denenen yöntemlerin hiçbiri bu internette istikrarlı çalışmadı; daha sonra yeniden denenecek.");
            }
            Verdict::Offline | Verdict::Cancelled => {}
        }
        v
    }

    fn targets(&self) -> Vec<Ipv4Addr> {
        let r = self.resolver.resolve(HOST, crate::doh::HEDGE_BACKGROUND).wait(Duration::from_secs(3)).filter(|v| !v.is_empty());
        r.or_else(|| self.resolver.fallback(HOST)).unwrap_or_default()
    }

    /// Tek sinama. Adresler ve mesaj boyu (tek / iki segment, Discord'unki gibi) donusumlu kullanilir.
    pub fn probe(&self, id: u8, ips: &[Ipv4Addr]) -> Option<Probe> {
        if self.stop.is_set() || ips.is_empty() {
            return None;
        }
        if !self.engine_running() {
            return Some(Probe::Offline);
        }
        let n = self.n.fetch_add(1, Relaxed) as usize;
        let r = (self.dial)(&self.tls, id, SocketAddr::from((ips[n % ips.len()], 443)), n % 2 == 1);
        if r != Probe::Pass && self.stop.wait(PAUSE_AFTER_BLOCK) {
            return None;
        }
        Some(r)
    }
}

/// Sinama baglantisini kayitta tutar; nasil cikilirsa cikilsin siler.
struct Registered<'a> {
    tls: &'a TlsHandler,
    key: (u16, u32),
}
impl Registered<'_> {
    fn applied(self) -> bool {
        let r = self.tls.unregister_probe(self.key);
        std::mem::forget(self);
        r
    }
}
impl Drop for Registered<'_> {
    fn drop(&mut self) {
        self.tls.unregister_probe(self.key);
    }
}

fn probe_once(tls: &TlsHandler, id: u8, to: SocketAddr, large: bool) -> Probe {
    let Ok(s) = TcpStream::connect_timeout(&to, CONNECT_TIMEOUT) else { return Probe::Offline };
    let (Ok(local), SocketAddr::V4(server)) = (s.local_addr(), to) else { return Probe::Offline };
    let key = (local.port(), u32::from(*server.ip()));
    tls.register_probe(key, id);
    let reg = Registered { tls, key };
    let passed = answered(s, large);
    // Yontem uygulanmadiysa (paket motordan gecmedi veya bolunemedi) sonuc o yontem hakkinda bir sey soylemez.
    match (passed, reg.applied()) {
        (true, true) => Probe::Pass,
        (false, true) => Probe::Blocked,
        (_, false) => Probe::Offline,
    }
}

/// Sunucuya gercekten ulasildi mi? Kucuk mesaj: tam TLS el sikismasi ve `discord.com` sertifikasinin dogrulanmasi (engel
/// sayfasi veya sahte yanit gecemez). Buyuk mesaj (Discord'unki gibi iki segment): sunucunun ServerHello'su ya da
/// "ortak sifre/surum yok" uyarisi.
fn answered(mut s: TcpStream, large: bool) -> bool {
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(ANSWER_TIMEOUT));
    let _ = s.set_write_timeout(Some(ANSWER_TIMEOUT));
    if !large {
        return native_tls::TlsConnector::new().is_ok_and(|c| c.connect(HOST, s).is_ok());
    }
    let mut b = [0u8; 7];
    if s.write_all(&veyro_core::sample::probe_hello(HOST, true)).is_err() || s.read_exact(&mut b).is_err() || b[1] != 3 {
        return false;
    }
    b[0] == 0x16 && b[5] == 2 || b[0] == 0x15 && matches!(b[6], 40 | 70)
}
