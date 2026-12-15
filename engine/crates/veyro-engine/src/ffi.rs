//! Arayuz (C#, WPF) ile motor arasindaki dar sinir. Kurallar:
//! - Rust panigi C# sinirini gecmez (`guard`); hata olursa guvenli varsayilan doner.
//! - Metinler UTF-16, sonu NUL. Motorun dondurdugu her metni cagiran `veyro_free` ile geri verir.
//! - Durum, "ad US deger RS" kayitlaridir (US = 0x1F, RS = 0x1E); ayraclar degerlerin icinden temizlenir.

use crate::app::controller;
use crate::service::{Driver, Status};
use crate::sync::LockExt;
use crate::{log, methods, startup, sys};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;
use veyro_core::health::{AlertEvent, AlertGate, FaultKind};

/// Arayuz ile motor ayni surumden mi? Degisen her sinir islevinde artirilir (bkz. ui/Engine/RustEngine.cs).
const ABI: i32 = 2;
const US: char = '\u{1f}';
const RS: char = '\u{1e}';

fn guard<T>(default: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

fn give(s: &str) -> *mut u16 {
    let v: Vec<u16> = s.encode_utf16().filter(|&c| c != 0).chain([0]).collect();
    Box::into_raw(v.into_boxed_slice()).cast()
}

/// # Safety
/// `p` NULL veya sonu NUL olan gecerli bir UTF-16 metin olmali.
unsafe fn take(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let n = (0..).take_while(|&i| *p.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

#[no_mangle]
pub extern "system" fn veyro_abi() -> i32 {
    ABI
}

/// # Safety
/// `p`, bu kitapligin dondurdugu ve henuz geri verilmemis bir metin (veya NULL) olmali.
#[no_mangle]
pub unsafe extern "system" fn veyro_free(p: *mut u16) {
    if !p.is_null() {
        let n = (0..).take_while(|&i| *p.add(i) != 0).count() + 1;
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n)));
    }
}

/// Acilis. `args`: komut satiri, US ile ayrilmis. -1: arayuzu ac; diger: cikis kodu.
/// # Safety
/// `args` gecerli bir metin olmali.
#[no_mangle]
pub unsafe extern "system" fn veyro_main(args: *const u16) -> i32 {
    let text = take(args);
    guard(1, || startup::run(&text.split(US).filter(|a| !a.is_empty()).map(String::from).collect::<Vec<_>>()))
}

/// VEYRO neyi bekliyor: 0 hicbir sey, 1 orijinal VEYRO, 2 GoodbyeDPI.
#[no_mangle]
pub extern "system" fn veyro_conflict() -> i32 {
    guard(0, || crate::app::CONFLICT.load(std::sync::atomic::Ordering::SeqCst) as i32)
}

/// GoodbyeDPI acikken: 0 sorulmadi (bekler), 1 bekle, 2 birlikte calistir.
#[no_mangle]
pub extern "system" fn veyro_goodbye() -> i32 {
    guard(0, || sys::settings::goodbye() as i32)
}

#[no_mangle]
pub extern "system" fn veyro_set_goodbye(v: i32) {
    guard((), || sys::settings::set_goodbye(v.clamp(0, 2) as u8))
}

/// Motorlari acar ve hazir olmalarini bekler (en cok ~5 sn).
#[no_mangle]
pub extern "system" fn veyro_start() {
    guard((), || {
        if let Some(c) = controller() {
            c.start_and_wait();
        }
    })
}

#[no_mangle]
pub extern "system" fn veyro_stop() {
    guard((), || {
        if let Some(c) = controller() {
            c.stop_service("");
        }
    })
}

#[no_mangle]
pub extern "system" fn veyro_is_active() -> i32 {
    guard(0, || controller().and_then(|c| c.service()).is_some_and(|s| s.is_active()) as i32)
}

fn kind_name(k: FaultKind) -> &'static str {
    match k {
        FaultKind::NetworkDown => "NetworkDown",
        FaultKind::DriverOpenFailed => "DriverOpenFailed",
        FaultKind::EngineRestarting => "EngineRestarting",
        FaultKind::EngineCoolingDown => "EngineCoolingDown",
        FaultKind::PacketPathStuck => "PacketPathStuck",
        FaultKind::DohUnreachable => "DohUnreachable",
        FaultKind::DnsSlow => "DnsSlow",
        FaultKind::IspReset => "IspReset",
        FaultKind::NoServerAnswer => "NoServerAnswer",
        FaultKind::MeasurementBlind => "MeasurementBlind",
        FaultKind::HighResource => "HighResource",
    }
}

struct Record(String);

impl Record {
    fn put(&mut self, key: &str, value: impl ToString) {
        let v = value.to_string().replace([US, RS], " ");
        self.0 += &format!("{key}{US}{v}{RS}");
    }
}

fn status_text(st: Option<&Status>, blocked: bool) -> String {
    let mut r = Record(String::new());
    let Some(s) = st else {
        // Motor yok: ya yeni aciliyor ya da orijinal VEYRO acik oldugu icin bekliyor (arayuz nedenini gosterir).
        r.put("driver", if blocked { Driver::CoolingDown.text() } else { Driver::Starting.text() });
        if blocked {
            r.put("error", "Eski VEYRO sürümü açık olduğu için bu sürüm bekliyor. Eskisini kapatınca kendiliğinden devam eder.");
        }
        return r.0;
    };
    r.put("active", s.active as u8);
    r.put("driver", format!("{}{}", s.driver.text(), if s.narrow_filter || s.driver != Driver::Active { "" } else { " (geniş filtre)" }));
    r.put("dns", if s.dns_active { "aktif" } else { "kapalı" });
    r.put("dnsAnswers", s.dns_answers);
    r.put("dohAnswers", s.doh_answers);
    r.put("dohFallbacks", s.doh_fallbacks);
    r.put("protected", s.protected);
    r.put("answered", s.answered);
    r.put("resets", s.resets);
    r.put("unanswered", s.unanswered);
    r.put("health", s.health as u8);
    r.put("strategy", s.strategy);
    r.put("lastCheck", &s.last_check);
    r.put("lastRecovery", &s.last_recovery);
    r.put("problems", s.problems);
    r.put("recoveriesOk", s.recoveries_ok);
    r.put("recoveriesTried", s.recoveries_tried);
    r.put("uptimeMs", s.uptime.as_millis());
    if let Some(e) = &s.last_error {
        r.put("error", e);
    }
    for f in &s.findings {
        r.put("finding", format!("{}|{}|{}|{}", kind_name(f.kind), f.level as u8, f.component, f.message));
    }
    r.0
}

#[no_mangle]
pub extern "system" fn veyro_status() -> *mut u16 {
    guard(std::ptr::null_mut(), || give(&controller().map_or_else(|| status_text(None, false), |c| status_text(c.status().as_ref(), c.blocked()))))
}

/// level: 0 bilgi, 1 tamam, 2 uyari, 3 hata.
/// # Safety
/// `text` gecerli bir metin olmali.
#[no_mangle]
pub unsafe extern "system" fn veyro_log(level: i32, text: *const u16) {
    let t = take(text);
    guard((), || match level {
        0 => log::info(t),
        1 => log::ok(t),
        2 => log::warn(t),
        _ => log::error(t),
    })
}

/// Yalnizca health.log'a.
/// # Safety
/// `text` gecerli bir metin olmali.
#[no_mangle]
pub unsafe extern "system" fn veyro_event(text: *const u16) {
    let t = take(text);
    guard((), || log::event(&t))
}

/// `seq`'ten sonraki olaylar: "sira US seviye US SS:DD:ss US metin RS". Yeni olay yoksa NULL.
#[no_mangle]
pub extern "system" fn veyro_log_since(seq: u64) -> *mut u16 {
    guard(std::ptr::null_mut(), || {
        let mut s = String::new();
        for e in log::since(seq) {
            s += &format!("{}{US}{}{US}{}{US}{}{RS}", e.seq, e.level as u8, e.time, e.text.replace([US, RS], " "));
        }
        if s.is_empty() { std::ptr::null_mut() } else { give(&s) }
    })
}

#[no_mangle]
pub extern "system" fn veyro_flush_dns() -> i32 {
    guard(0, || sys::flush_dns() as i32)
}

#[no_mangle]
pub extern "system" fn veyro_tray() -> i32 {
    guard(0, || sys::settings::tray() as i32)
}

#[no_mangle]
pub extern "system" fn veyro_set_tray(on: i32) {
    guard((), || {
        // --demo: motor baslatilmamistir; gercek ayar dosyasina yazilmaz.
        if controller().is_some() {
            sys::settings::set_tray(on != 0);
        }
    })
}

#[no_mangle]
pub extern "system" fn veyro_autostart() -> i32 {
    guard(0, || sys::autostart::is_enabled() as i32)
}

/// Orijinal VEYRO'nun da "Windows acilinca baslat" gorevi var mi? (ikisi ayni anda calisamaz; arayuz bunu soyler)
#[no_mangle]
pub extern "system" fn veyro_original_autostart() -> i32 {
    guard(0, || sys::autostart::exists("VEYRO") as i32)
}

/// Basarili: NULL. Degilse kullaniciya gosterilecek neden.
#[no_mangle]
pub extern "system" fn veyro_set_autostart(on: i32) -> *mut u16 {
    const FAILED: &str = "Windows açılınca başlatma ayarı değiştirilemedi.";
    let r = guard(Err(FAILED.to_string()), || match on {
        0 if sys::autostart::disable() => Ok(()),
        0 => Err(FAILED.into()),
        _ => sys::autostart::enable(),
    });
    r.map_or_else(|e| give(&e), |_| std::ptr::null_mut())
}

/// Baglanti yontemi sayfasi: "summary", "manual" (-1 otomatik), "active", "testing" ve yontem basina
/// "method" = kimlik|ad|aciklama|renk|sagdaki yazi.
#[no_mangle]
pub extern "system" fn veyro_methods() -> *mut u16 {
    guard(std::ptr::null_mut(), || {
        let st = controller().and_then(|c| c.status());
        let active = st.as_ref().is_some_and(|s| s.active);
        let m = st.as_ref().map(|s| &s.method);
        let manual = methods::manual(m, sys::settings::method());
        let mut r = Record(String::new());
        r.put("summary", methods::summary(manual, m.filter(|_| active).map(|m| m.current)));
        r.put("manual", manual.map_or(-1, i32::from));
        r.put("active", active as u8);
        r.put("testing", m.is_some_and(|m| m.testing) as u8);
        for (id, name, text) in methods::METHODS {
            let (note, color) = m.and_then(|m| methods::note(id, m, active)).unwrap_or_default();
            r.put("method", format!("{id}|{name}|{text}|{color}|{note}"));
        }
        give(&r.0)
    })
}

/// `id` < 0: otomatik. Kaydedilir ve hemen uygulanir. Listede olmayan kimlik yok sayilir.
#[no_mangle]
pub extern "system" fn veyro_set_method(id: i32) {
    guard((), || {
        let Some(c) = controller() else { return };
        if id < 0 {
            c.set_method(None);
        } else if let Some(m) = methods::METHODS.iter().find(|m| i32::from(m.0) == id) {
            c.set_method(Some(m.0));
        }
    })
}

#[no_mangle]
pub extern "system" fn veyro_test_methods() {
    guard((), || {
        if let Some(c) = controller() {
            c.test_methods();
        }
    })
}

/// Bekleyen Windows bildirimi: "baslik US metin" (bir kez verilir) veya NULL.
#[no_mangle]
pub extern "system" fn veyro_notice() -> *mut u16 {
    guard(std::ptr::null_mut(), || crate::app::NOTICE.locked().take().map_or(std::ptr::null_mut(), |(t, m)| give(&format!("{t}{US}{m}"))))
}

static ALERTS: Mutex<Option<AlertGate>> = Mutex::new(None);

/// Suren sorun bildirimi karari (60 sn kirmizi, bolum basina bir, 10 dk bekleme). Doner: arayuzdeki AlertEvent sirasi.
/// Orijinal VEYRO acik diye beklemek baglanti sorunu degildir: bildirim verilmez.
#[no_mangle]
pub extern "system" fn veyro_alert(critical: i32, now_ms: u64) -> i32 {
    guard(0, || {
        let critical = critical != 0 && !controller().is_some_and(|c| c.blocked());
        match ALERTS.locked().get_or_insert_with(AlertGate::default).update(critical, now_ms) {
            AlertEvent::None => 0,
            AlertEvent::CriticalStarted => 1,
            AlertEvent::Notify => 2,
            AlertEvent::NotifySuppressed => 3,
            AlertEvent::RecoveredQuietly => 4,
            AlertEvent::RecoveredAfterAlert => 5,
        }
    })
}
