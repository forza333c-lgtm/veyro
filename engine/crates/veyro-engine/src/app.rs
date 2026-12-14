//! Motorun denetleyicisi: kullanicinin istegini (Baslat/Duraklat) tutar, motorlari ona uydurur. Pencere, tepsi simgesi
//! ve bildirim burada DEGILDIR: onlar orijinal VEYRO'nun WPF arayuzudur ve motoru `ffi.rs` uzerinden kullanir.

use crate::log;
use crate::service::{Options, Service, Status};
use crate::sync::{LockExt, Reconciler};
use crate::sys;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub struct Controller {
    opt: Options,
    service: Reconciler<Service>,
    /// Kullanicinin istegi (Baslat/Duraklat).
    wanted: AtomicBool,
    /// Orijinal VEYRO acik: istek korunur ama motorlar kapali tutulur.
    blocked: AtomicBool,
}

static CONTROLLER: OnceLock<Arc<Controller>> = OnceLock::new();

/// Pencerenin gosterecegi Windows bildirimi (baslik, metin).
pub static NOTICE: Mutex<Option<(&str, &str)>> = Mutex::new(None);

pub fn controller() -> Option<&'static Arc<Controller>> {
    CONTROLLER.get()
}

impl Controller {
    pub fn init(opt: Options) -> &'static Arc<Controller> {
        CONTROLLER.get_or_init(|| {
            Arc::new(Controller { opt, service: Reconciler::default(), wanted: AtomicBool::new(true), blocked: AtomicBool::new(false) })
        })
    }

    pub fn set_wanted(&self, v: bool) {
        self.wanted.store(v, SeqCst);
    }

    pub fn set_blocked(&self, v: bool) {
        self.blocked.store(v, SeqCst);
    }

    pub fn blocked(&self) -> bool {
        self.blocked.load(SeqCst)
    }

    pub fn user_wants(&self) -> bool {
        self.wanted.load(SeqCst)
    }

    /// Motorlar acik olmali mi? (istek var, cakisma yok)
    pub fn protection_wanted(&self) -> bool {
        self.user_wants() && !self.blocked()
    }

    pub fn service(&self) -> Option<Arc<Service>> {
        self.service.current()
    }

    pub fn status(&self) -> Option<Status> {
        self.service().map(|s| s.status())
    }

    /// Motorlari SON istege uydurur; bitince doner. Cagri sirasi onemsiz: her cagri kilit altinda guncel istegi okur, bu
    /// yuzden hizli Baslat/Duraklat'ta gec kalan bir thread eski karari uygulayamaz.
    fn reconcile(&self) {
        self.service.apply(|| self.protection_wanted(), || {
                let mut o = self.opt.clone();
                o.strategy = o.strategy.or_else(sys::settings::method); // komut satiri secimi bu oturumda ustundur
                Service::new(o)
            }, |s| s.start(), |s| s.stop());
    }

    /// Istegi kaydeder ve motorlari ARKA PLANDA acar (acilista arayuzu bekletmez).
    pub fn start_service(self: &Arc<Self>) {
        self.set_wanted(true);
        let me = self.clone();
        if std::thread::Builder::new().name("VX-Control".into()).spawn(move || me.reconcile()).is_err() {
            self.reconcile();
        }
    }

    /// Motorlar acilana (veya acilamadigi anlasilana) kadar bekler.
    pub fn start_and_wait(&self) {
        self.set_wanted(true);
        self.reconcile();
    }

    /// Baglanti yontemi: `None` otomatik. Kaydedilir ve hemen uygulanir.
    pub fn set_method(&self, id: Option<u8>) {
        sys::settings::set_method(id);
        if let Some(s) = self.service() {
            s.tuner.set_manual(id);
        }
    }

    /// Butun yontemleri dener; yontemi degistirmez, yalnizca sonuc gosterir.
    pub fn test_methods(&self) {
        if let Some(s) = self.service() {
            s.tuner.request(crate::tuner::Why::Test);
        }
    }

    /// `reason`: health.log satiri; pencere kendi nedenini zaten yazar, o zaman bostur.
    pub fn stop_service(&self, reason: &str) {
        if !reason.is_empty() && self.service().is_some() {
            log::event(&format!("Duraklatılıyor: {reason}"));
        }
        self.set_wanted(false);
        self.reconcile();
    }
}

/// Orijinal VEYRO sonradan acilirsa (ornek: ikisinin de otomatik baslatmasi acik) iki surucu ayni paketleri
/// isleyip baglantiyi bozmasin: bu surum kendini duraklatir; orijinal kapaninca kaldigi yerden devam eder.
pub fn spawn_conflict_watch(c: &'static Arc<Controller>) {
    std::thread::Builder::new()
        .name("VX-Conflict".into())
        .spawn(|| {
            let t0 = Instant::now();
            loop {
                let original = sys::original_veyro_running();
                let was = c.blocked.swap(original, SeqCst);
                if original && !was {
                    let active = c.user_wants();
                    if c.service().is_some() {
                        log::event("Duraklatılıyor: orijinal VEYRO açıldı");
                    }
                    c.reconcile();
                    if active {
                        log::warn("Eski VEYRO sürümü açıldı; çakışmamak için bu sürüm duraklatıldı.");
                        *NOTICE.locked() = Some((
                            "VEYRO duraklatıldı",
                            "Eski VEYRO sürümü açık olduğu için bu sürüm duraklatıldı. Eskisini kapatınca kendiliğinden devam eder.",
                        ));
                    }
                } else if !original && was && c.user_wants() {
                    log::info("Eski VEYRO sürümü kapandı; bu sürüm devam ediyor.");
                    c.reconcile();
                }
                // Oturum acilisinda ikisi ayni anda baslayabilir: ilk dakika sik bak.
                std::thread::sleep(Duration::from_millis(if t0.elapsed() < Duration::from_secs(60) { 250 } else { 2000 }));
            }
        })
        .ok();
}
