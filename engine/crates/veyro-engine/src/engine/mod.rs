//! Bir WinDivert tanitici + bir thread. Denetimli: alma dongusu biterse tanitici otomatik yeniden acilir
//! (sinirli: 10 dk'da 5 cokusten sonra 60 sn bekleme). Tanitici yalnizca kendi thread'i tarafindan, yazma kilidiyle
//! kapatilir; baska thread'lerin her cagrisi (gonderim, durdurma) okuma kilidi altindadir: kapali taniticiya dokunulmaz.

pub mod dns;
pub mod outcome;
pub mod tls;
pub mod voice;

use crate::sync::{LockExt, RwExt, StopSignal};
use crate::windivert::{self, Address, Driver, Handle};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const MAX_CRASHES_PER_WINDOW: usize = 5;
pub const CRASH_WINDOW: Duration = Duration::from_secs(600);
pub const CRASH_COOLDOWN: Duration = Duration::from_secs(60);
/// Alim kesilemediyse (surucu hatasi) durdurma en cok bu kadar surer.
const FORCED_STOP: Duration = Duration::from_secs(1);
pub const SLOW_OPEN_AFTER: u32 = 30;
pub const SLOW_OPEN_BACKOFF: Duration = Duration::from_secs(30);

/// Her motorun paylasilan durumu (arayuz, saglik izleme ve diger thread'ler okur).
pub struct Shared {
    pub name: &'static str,
    pub running: AtomicBool,
    pub cooling_down: AtomicBool,
    pub stop: StopSignal,
    driver: Option<&'static dyn Driver>,
    /// Surucu bu tanitici icin alimi kesti: kuyruk sonludur ve sonuna kadar bosaltilabilir.
    draining: AtomicBool,
    pub restarts: AtomicU32,
    pub open_failures: AtomicU32,
    pub packet_errors: AtomicU64,
    pub packets: AtomicU64,
    /// Islenmekte olan paketin baslangici (monotonik ms | 1), bostayken 0.
    busy_since: AtomicU64,
    pub last_error: Mutex<Option<String>>,
    handle: RwLock<Handle>,
    /// Filtre baska bir surumle degistirildiyse (yedek filtre) aciklama.
    pub filter_note: Mutex<Option<String>>,
}

impl Shared {
    fn new(name: &'static str, driver: Option<&'static dyn Driver>) -> Arc<Self> {
        Arc::new(Shared {
            name,
            running: AtomicBool::new(false),
            cooling_down: AtomicBool::new(false),
            stop: StopSignal::default(),
            driver,
            draining: AtomicBool::new(false),
            restarts: AtomicU32::new(0),
            open_failures: AtomicU32::new(0),
            packet_errors: AtomicU64::new(0),
            packets: AtomicU64::new(0),
            busy_since: AtomicU64::new(0),
            last_error: Mutex::new(None),
            handle: RwLock::new(Handle::INVALID),
            filter_note: Mutex::new(None),
        })
    }

    pub fn busy_ms(&self) -> u64 {
        let b = self.busy_since.load(Relaxed);
        if b == 0 { 0 } else { crate::clock::now_ms().saturating_sub(b) }
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.locked().clone()
    }

    /// Baska bir thread'den gonderim (ornek: gecikmeli DNS yaniti). Tanitici kapaliysa `false`.
    pub fn send_from_other_thread(&self, pkt: &mut [u8], addr: &mut Address) -> bool {
        let h = self.handle.reading();
        h.is_valid() && self.driver.is_some_and(|d| d.send(*h, pkt, addr))
    }

    /// Alinan bir paketi baska bir thread'den degistirmeden geri gonderir (cevaplanamayan DNS sorgusu kaybolmasin).
    pub fn reinject_from_other_thread(&self, pkt: &[u8], addr: &Address) -> bool {
        let h = self.handle.reading();
        h.is_valid() && self.driver.is_some_and(|d| d.send_raw(*h, pkt, addr))
    }

    /// Alimi keser: kuyruktaki paketler islenip gonderilir, sonra dongu biter. Okuma kilidi cagri boyunca tutulur;
    /// motor thread'i taniticiyi bu sirada kapatamaz.
    fn shutdown_recv(&self) {
        let h = self.handle.reading();
        if h.is_valid() {
            if self.driver.is_some_and(|d| d.shutdown_recv(*h)) {
                self.draining.store(true, SeqCst);
            }
        }
    }

    /// Takilan paket yolu kurtarmasi: tanitici kapatilir (trafik normal akar), denetleyici yeniden acar.
    pub fn force_release(&self) {
        self.shutdown_recv();
    }
}

/// Motor thread'inin her paket icin kullandigi kazima alani.
pub struct Io<'a> {
    pub api: &'a dyn Driver,
    pub h: Handle,
    pub shared: &'a Shared,
}

impl Io<'_> {
    #[inline]
    pub fn pass(&self, pkt: &[u8], addr: &Address) {
        if !self.api.send_raw(self.h, pkt, addr) {
            self.shared.packet_errors.fetch_add(1, Relaxed);
        }
    }
    #[inline]
    pub fn send(&self, pkt: &mut [u8], addr: &mut Address) -> bool {
        self.api.send(self.h, pkt, addr)
    }
}

pub trait Handler: Send + Sync + 'static {
    fn name(&self) -> &'static str;
    /// Tercih edilen filtre ve derlenemezse kullanilacak yedek filtre.
    fn filters(&self) -> (&'static str, Option<&'static str>);
    fn flags(&self) -> u64 {
        0
    }
    /// Yalnizca tanitici tutulur (DROP): kullanici modunda hic paket islenmez.
    fn hold_only(&self) -> bool {
        false
    }
    /// Tanitici acildiginda (ilk kez veya yeniden).
    fn on_open(&self, _shared: &Arc<Shared>) {}
    fn on_packet(&self, io: &Io, pkt: &mut [u8], addr: &mut Address);
    /// Sniff kipinde paket zaten yolda: hata durumunda geri gonderilmez.
    fn is_sniff(&self) -> bool {
        self.flags() & windivert::FLAG_SNIFF != 0
    }
}

pub struct Engine {
    pub shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    pub fn start<H: Handler>(handler: Arc<H>) -> Arc<Engine> {
        Self::start_with(handler, windivert::api().map(|a| a as &'static dyn Driver))
    }

    pub fn start_with<H: Handler>(handler: Arc<H>, driver: Result<&'static dyn Driver, &str>) -> Arc<Engine> {
        let shared = Shared::new(handler.name(), driver.ok());
        if let Err(e) = driver {
            *shared.last_error.locked() = Some(e.to_string());
            shared.open_failures.store(SLOW_OPEN_AFTER, Relaxed);
            return Arc::new(Engine { shared, thread: Mutex::new(None) });
        }
        let s2 = shared.clone();
        let t = std::thread::Builder::new()
            .name(format!("VX-{}", handler.name()))
            .spawn(move || {
                crate::sys::raise_thread_priority();
                // Denetleyicinin kendisi panik atarsa: tanitici OpenHandle ile kapanir (trafik akar), yeniden denenir.
                while std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| supervise(&handler, &s2))).is_err() {
                    *s2.last_error.locked() = Some("beklenmeyen iç hata".into());
                    s2.restarts.fetch_add(1, Relaxed);
                    if s2.stop.wait(CRASH_COOLDOWN) {
                        break;
                    }
                }
            });
        let thread = match t {
            Ok(t) => Some(t),
            Err(e) => {
                *shared.last_error.locked() = Some(format!("motor thread'i açılamadı: {e}"));
                shared.open_failures.store(SLOW_OPEN_AFTER, Relaxed);
                None
            }
        };
        Arc::new(Engine { shared, thread: Mutex::new(thread) })
    }

    /// Durdurmayi baslatir, beklemez. Tanitici henuz acilmamissa motor thread'i yayimlayinca sinyali kendisi gorur.
    pub fn signal_stop(&self) {
        self.shared.stop.set();
        self.shared.shutdown_recv();
    }

    /// Durdurur ve en fazla `wait` kadar bekler; bittiyse `true`. Idempotent.
    pub fn stop(&self, wait: Duration) -> bool {
        self.signal_stop();
        let mut slot = self.thread.locked();
        if let Some(t) = slot.take() {
            let deadline = Instant::now() + wait;
            while !t.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                if !self.shared.draining.load(SeqCst) {
                    self.shared.shutdown_recv(); // ilk cagri basarisiz oldu veya tanitici yeni acildi
                }
            }
            if !t.is_finished() {
                *slot = Some(t); // sahiplik birakilmaz: sonraki cagri yeniden bekleyebilir
                return false;
            }
            let _ = t.join();
        }
        true
    }
}

/// Acik tanitici: her cikis yolunda (hata, panik, durdurma) kapatilir; yoksa filtre trafigi tutmaya devam ederdi.
struct OpenHandle<'a> {
    shared: &'a Shared,
    api: &'a dyn Driver,
    h: Handle,
}

impl Drop for OpenHandle<'_> {
    fn drop(&mut self) {
        self.shared.running.store(false, SeqCst);
        self.shared.busy_since.store(0, Relaxed);
        let mut w = self.shared.handle.writing();
        self.api.close(self.h);
        *w = Handle::INVALID;
    }
}

fn supervise<H: Handler>(handler: &Arc<H>, s: &Arc<Shared>) {
    let Some(api) = s.driver else { return };
    // Filtre secimi: once tercih edilen (cekirdekte daha dar, daha az kullanici-modu isi), olmazsa yedek.
    let (pref, fallback) = handler.filters();
    let filter = match (api.check_filter(pref), fallback) {
        (Ok(()), _) => pref,
        (Err(e), Some(fb)) => {
            crate::log::warn(format!("{} motoru: dar filtre derlenemedi ({e}); genis filtre kullanılıyor.", s.name));
            *s.filter_note.locked() = Some(e);
            fb
        }
        (Err(e), None) => {
            *s.last_error.locked() = Some(format!("Geçersiz filtre: {e}"));
            return;
        }
    };

    let started = Instant::now();
    let mut backoff = Duration::from_millis(100);
    let mut failures = 0u32;
    let mut crashes: VecDeque<Instant> = VecDeque::new();
    let open_clock = Instant::now();
    while !s.stop.is_set() {
        let h = match api.open(filter, 0, handler.flags()) {
            Ok(h) => h,
            Err(err) => {
                failures += 1;
                s.open_failures.store(failures, Relaxed);
                *s.last_error.locked() = Some(windivert::describe_open_error(err));
                if failures == 3 {
                    crate::log::error(format!("{} motoru açılamıyor, tekrar deneniyor: {}", s.name, windivert::describe_open_error(err)));
                }
                if failures == SLOW_OPEN_AFTER {
                    crate::log::error(format!("{} motoru {failures} denemede açılamadı; 30 sn arayla denenecek. Discord bu sırada VEYRO olmadan bağlanır.", s.name));
                }
                let wait = if failures >= SLOW_OPEN_AFTER {
                    SLOW_OPEN_BACKOFF
                } else if started.elapsed() < Duration::from_secs(90) {
                    // Windows acilisi: BFE / surucu servisi birkac saniye icinde hazir olur; hizli dene ki
                    // Discord'un ilk baglantilari korumasiz gitmesin (orijinalde 2 sn'ye kadar uzuyordu).
                    Duration::from_millis(250)
                } else {
                    backoff
                };
                if s.stop.wait(wait) {
                    break;
                }
                backoff = (backoff * 2).min(Duration::from_secs(2));
                continue;
            }
        };
        let open = OpenHandle { shared: s, api, h };
        if !handler.hold_only() {
            // Kuyruk: uzun sure islenmeyen paket Windows tarafindan dusurulmesin diye makul sinirlar.
            api.set_param(h, windivert::PARAM_QUEUE_LENGTH, 8192);
            api.set_param(h, windivert::PARAM_QUEUE_TIME, 2000);
        }
        s.draining.store(false, SeqCst);
        *s.handle.writing() = h;
        // Durdurma, tanitici yayimlanmadan once geldiyse kimse alimi kesmedi: burada kesilir. Dongu yine calisir ki
        // acilistan beri kuyruga giren paketler kaybolmasin.
        if s.stop.is_set() {
            s.shutdown_recv();
        }
        if failures > 0 {
            crate::log::warn(format!("{} motoru {failures} başarısız denemeden sonra açıldı (+{} ms).", s.name, open_clock.elapsed().as_millis()));
        }
        failures = 0;
        backoff = Duration::from_millis(100);
        s.open_failures.store(0, Relaxed);
        s.running.store(true, SeqCst);
        handler.on_open(s);

        let result = if handler.hold_only() {
            s.stop.wait_forever();
            Ok(())
        } else {
            run(&**handler, api, h, s)
        };
        drop(open);
        if s.stop.is_set() {
            break;
        }
        if let Err(e) = result {
            *s.last_error.locked() = Some(e);
        }
        s.restarts.fetch_add(1, Relaxed);
        let now = Instant::now();
        crashes.push_back(now);
        while crashes.front().is_some_and(|t| now - *t > CRASH_WINDOW) {
            crashes.pop_front();
        }
        if crashes.len() >= MAX_CRASHES_PER_WINDOW {
            crate::log::error(format!("{} motoru 10 dakikada {} kez durdu; 60 sn beklenip tekrar denenecek. Bu sırada trafik normal akar.", s.name, crashes.len()));
            s.cooling_down.store(true, Relaxed);
            crashes.clear();
            let cancelled = s.stop.wait(CRASH_COOLDOWN);
            s.cooling_down.store(false, Relaxed);
            if cancelled {
                break;
            }
        } else {
            crate::log::warn(format!("{} motoru durdu ({}); yeniden başlatılıyor.", s.name, s.last_error().unwrap_or_else(|| "bilinmeyen".into())));
            if s.stop.wait(Duration::from_millis(300)) {
                break;
            }
        }
    }
}

/// Varsayilan dongu: al -> isle. Hata durumunda paket geri gonderilir (fail-open).
fn run<H: Handler>(handler: &H, api: &dyn Driver, h: Handle, s: &Shared) -> Result<(), String> {
    let mut buf = vec![0u8; windivert::MAX_PACKET];
    let mut stop_seen: Option<Instant> = None;
    let mut addr = Address::default();
    let mut consecutive = 0u32;
    let io = Io { api, h, shared: s };
    loop {
        let len = match api.recv(h, &mut buf, &mut addr) {
            Ok(n) => n,
            Err(err) => {
                // 232 ERROR_NO_DATA: shutdown; 6/995: tanitici kapandi
                if err == 232 || err == 6 || err == 995 || s.stop.is_set() {
                    return if s.stop.is_set() { Ok(()) } else { Err(format!("tanıtıcı kapandı ({err})")) };
                }
                if err == 122 {
                    s.packet_errors.fetch_add(1, Relaxed);
                    continue; // tampon yetersiz (MAX_PACKET ile olmaz)
                }
                consecutive += 1;
                if consecutive > 500 {
                    return Err(format!("WinDivertRecv hata {err}"));
                }
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        consecutive = 0;
        s.packets.fetch_add(1, Relaxed);
        s.busy_since.store(crate::clock::now_ms() | 1, Relaxed);
        let pkt = &mut buf[..len];
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler.on_packet(&io, pkt, &mut addr)));
        if r.is_err() {
            s.packet_errors.fetch_add(1, Relaxed);
            if !handler.is_sniff() {
                io.pass(&buf[..len], &addr);
            }
        }
        s.busy_since.store(0, Relaxed);
        // Durdurulunca kuyruk bosalana (232) kadar surer, paket kaybolmaz. Alim kesilemediyse kuyruk bitmeyebilir: sinirla.
        if s.stop.is_set() && !s.draining.load(SeqCst) && stop_seen.get_or_insert_with(Instant::now).elapsed() > FORCED_STOP {
            return Ok(());
        }
    }
}

/// Discord'un Cloudflare araligina (162.159.128.0/20) giden QUIC (UDP/443) cekirdekte dusurulur; ayni blogun Discord disi
/// hizmetleri (ornek: Cloudflare WARP, 162.159.192+) etkilenmez. Kullanici modunda is yok.
pub struct QuicBlock;

impl Handler for QuicBlock {
    fn name(&self) -> &'static str {
        "QUIC"
    }
    fn filters(&self) -> (&'static str, Option<&'static str>) {
        ("outbound and udp.DstPort == 443 and ip.DstAddr >= 162.159.128.0 and ip.DstAddr <= 162.159.143.255", None)
    }
    fn flags(&self) -> u64 {
        windivert::FLAG_DROP
    }
    fn hold_only(&self) -> bool {
        true
    }
    fn on_packet(&self, _io: &Io, _pkt: &mut [u8], _addr: &mut Address) {}
}
