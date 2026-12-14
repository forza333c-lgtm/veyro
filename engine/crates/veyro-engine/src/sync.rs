//! Esanlilik yardimcilari: zehirlenmeye dayanikli kilitler, yoklamasiz durdurma sinyali, sinirli is havuzu.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

/// Bir thread panik atsa da korunan veri kullanilmaya devam eder: tek bir hata tum korumayi kalici durdurmasin.
pub trait LockExt<T: ?Sized> {
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> LockExt<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub trait RwExt<T: ?Sized> {
    fn reading(&self) -> RwLockReadGuard<'_, T>;
    fn writing(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> RwExt<T> for RwLock<T> {
    fn reading(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|e| e.into_inner())
    }
    fn writing(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(|e| e.into_inner())
    }
}

/// Bir kez verilen durdurma sinyali. Bekleyenler yoklama yapmadan, aninda uyanir.
#[derive(Default)]
pub struct StopSignal {
    stopped: Mutex<bool>,
    cv: Condvar,
}

impl StopSignal {
    pub fn set(&self) {
        *self.stopped.locked() = true;
        self.cv.notify_all();
    }
    pub fn is_set(&self) -> bool {
        *self.stopped.locked()
    }
    /// En fazla `d` bekler; durdurulduysa `true`.
    pub fn wait(&self, d: Duration) -> bool {
        let g = self.stopped.locked();
        let (g, _) = self.cv.wait_timeout_while(g, d, |s| !*s).unwrap_or_else(|e| e.into_inner());
        *g
    }
    pub fn wait_forever(&self) {
        let g = self.stopped.locked();
        drop(self.cv.wait_while(g, |s| !*s).unwrap_or_else(|e| e.into_inner()));
    }
}

/// "Bir seyler degisti" sayaci: bekleyen, gordugu son degerden farkli olunca veya sure dolunca uyanir.
#[derive(Default)]
pub struct Pulse {
    generation: Mutex<u64>,
    cv: Condvar,
}

impl Pulse {
    pub const fn new() -> Self {
        Pulse { generation: Mutex::new(0), cv: Condvar::new() }
    }
    pub fn bump(&self) {
        let mut g = self.generation.locked();
        *g = g.wrapping_add(1);
        drop(g);
        self.cv.notify_all();
    }
    pub fn current(&self) -> u64 {
        *self.generation.locked()
    }
    pub fn wait_change(&self, seen: u64, timeout: Option<Duration>) {
        let g = self.generation.locked();
        match timeout {
            Some(t) => drop(self.cv.wait_timeout_while(g, t, |n| *n == seen).unwrap_or_else(|e| e.into_inner())),
            None => drop(self.cv.wait_while(g, |n| *n == seen).unwrap_or_else(|e| e.into_inner())),
        }
    }
}

/// Tek calisan nesneyi istenen duruma getirir. Cagri sirasi onemsiz: kilit altinda hep GUNCEL istek okunur.
pub struct Reconciler<S> {
    gate: Mutex<()>,
    slot: Mutex<Option<Arc<S>>>,
}

impl<S> Default for Reconciler<S> {
    fn default() -> Self {
        Reconciler { gate: Mutex::new(()), slot: Mutex::new(None) }
    }
}

impl<S> Reconciler<S> {
    pub fn current(&self) -> Option<Arc<S>> {
        self.slot.locked().clone()
    }

    /// `make` -> yayimla -> `start`; veya `stop` -> kaldir. Istek bu sirada degisirse dongu yeniden uygular.
    pub fn apply(&self, want: impl Fn() -> bool, make: impl Fn() -> Arc<S>, start: impl Fn(&Arc<S>), stop: impl Fn(&Arc<S>)) {
        let _g = self.gate.locked();
        loop {
            match (want(), self.current()) {
                (true, None) => {
                    let s = make();
                    *self.slot.locked() = Some(s.clone());
                    start(&s);
                }
                (false, Some(s)) => {
                    stop(&s);
                    *self.slot.locked() = None;
                }
                _ => return,
            }
        }
    }
}

/// Yenilenebilir kaynak (ornek: acik baglanti havuzu). Eski nesille baslayip sonradan hata veren is, o arada yenilenmis
/// saglam nesli atmaz.
pub struct Renewable<T> {
    current: Mutex<(u64, T)>,
    make: Box<dyn Fn() -> T + Send + Sync>,
}

impl<T: Clone> Renewable<T> {
    pub fn new(make: impl Fn() -> T + Send + Sync + 'static) -> Self {
        Renewable { current: Mutex::new((0, make())), make: Box::new(make) }
    }

    /// Her durumda yeniler (ag degisti).
    pub fn renew(&self) {
        let fresh = (self.make)();
        let mut c = self.current.locked();
        *c = (c.0 + 1, fresh);
    }

    /// Guncel nesille calistirir; hata olursa ve nesil hala guncelse yeniler.
    pub fn run<R, E>(&self, f: impl FnOnce(T) -> Result<R, E>) -> Result<R, E> {
        let (generation, t) = self.current.locked().clone();
        let r = f(t);
        if r.is_err() {
            let fresh = (self.make)();
            let mut c = self.current.locked();
            if c.0 == generation {
                *c = (generation + 1, fresh);
            }
        }
        r
    }
}

type Job = Box<dyn FnOnce() + Send>;

struct PoolState {
    urgent: VecDeque<(String, Job)>,
    background: VecDeque<(String, Job)>,
    threads: usize,
    idle: usize,
    background_running: usize,
    closed: bool,
}

/// Sinirli is havuzu. Thread'ler gerektikce acilir, bosta kalinca kapanir (bosta maliyet yok). Acil isler one gecer
/// ve arka plan isleri havuzun tamamini hicbir zaman dolduramaz.
pub struct Pool {
    name: &'static str,
    max_threads: usize,
    max_background: usize,
    max_queue: usize,
    linger: Duration,
    state: Mutex<PoolState>,
    cv: Condvar,
}

impl Pool {
    pub fn new(name: &'static str, max_threads: usize, max_background: usize, max_queue: usize, linger: Duration) -> Arc<Pool> {
        Arc::new(Pool {
            name,
            max_threads,
            max_background,
            max_queue,
            linger,
            state: Mutex::new(PoolState { urgent: VecDeque::new(), background: VecDeque::new(), threads: 0, idle: 0, background_running: 0, closed: false }),
            cv: Condvar::new(),
        })
    }

    /// Arka plan isleri kuyrugun yarisini gecemez: acil is icin hep yer kalir. Kuyruk doluysa veya hic thread acilamiyorsa `false`: is calistirilmaz ve dusurulur.
    pub fn submit(self: &Arc<Self>, key: &str, urgent: bool, job: impl FnOnce() + Send + 'static) -> bool {
        let mut s = self.state.locked();
        if s.closed || s.urgent.len() + s.background.len() >= self.max_queue || !urgent && s.background.len() >= self.max_queue.div_ceil(2) {
            return false;
        }
        let item = (key.to_owned(), Box::new(job) as Job);
        if urgent {
            s.urgent.push_back(item);
        } else {
            s.background.push_back(item);
        }
        let waiting = s.urgent.len() + s.background.len();
        if s.idle < waiting && s.threads < self.max_threads {
            let me = self.clone();
            if std::thread::Builder::new().name(self.name.into()).spawn(move || me.work()).is_ok() {
                s.threads += 1;
            } else if s.threads == 0 {
                let dropped = if urgent { s.urgent.pop_back() } else { s.background.pop_back() };
                drop(s);
                drop(dropped);
                return false;
            }
        }
        drop(s);
        self.cv.notify_one();
        true
    }

    /// Bu addaki bekleyen arka plan islerini acil yapar (kullanici simdi bekliyor).
    pub fn promote(self: &Arc<Self>, key: &str) {
        let mut s = self.state.locked();
        let (hit, rest): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut s.background).into_iter().partition(|(k, _)| k == key);
        s.background = rest;
        if hit.is_empty() {
            return;
        }
        s.urgent.extend(hit);
        // Arka plan siniri yuzunden thread acilmamis olabilir.
        if s.idle == 0 && s.threads < self.max_threads {
            let me = self.clone();
            if std::thread::Builder::new().name(self.name.into()).spawn(move || me.work()).is_ok() {
                s.threads += 1;
            }
        }
        drop(s);
        self.cv.notify_all();
    }

    /// Havuzu kapatir: bekleyen isler dusurulur (bekleyenleri uyanir), bostaki thread'ler hemen biter, suren is kendi biter.
    /// Yoksa art arda ac-kapada her servisin iscileri `linger` boyunca ust uste birikirdi.
    pub fn close(&self) {
        let mut s = self.state.locked();
        s.closed = true;
        let dropped = (std::mem::take(&mut s.urgent), std::mem::take(&mut s.background));
        drop(s);
        self.cv.notify_all();
        drop(dropped); // kilit disinda: isin birakilmasi baska kilitler alabilir
    }

    #[cfg(test)]
    pub fn threads(&self) -> usize {
        self.state.locked().threads
    }

    fn work(self: Arc<Self>) {
        let mut idle_since = Instant::now();
        let mut s = self.state.locked();
        loop {
            let (job, background) = if let Some((_, j)) = s.urgent.pop_front() {
                (j, false)
            } else if s.background_running < self.max_background && !s.background.is_empty() {
                s.background_running += 1;
                (s.background.pop_front().unwrap().1, true)
            } else {
                let left = self.linger.saturating_sub(idle_since.elapsed());
                if left.is_zero() || s.closed {
                    s.threads -= 1;
                    return;
                }
                s.idle += 1;
                s = self.cv.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
                s.idle -= 1;
                continue;
            };
            drop(s);
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            s = self.state.locked();
            if background {
                s.background_running -= 1;
            }
            idle_since = Instant::now();
        }
    }
}
