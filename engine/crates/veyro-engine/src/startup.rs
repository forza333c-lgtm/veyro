//! Acilis: komut satiri, tek ornek, yonetici izni, cakisma denetimi. Motorlar pencereden ONCE acilir.

use crate::app::{self, Controller};
use crate::service::Options;
use crate::sys::{self, autostart, instance};
use crate::{clock, log, selftest, windivert};

/// `run` bunu dondururse cagiran (VEYRO.exe) arayuzu acar; baska her deger surecin cikis kodudur.
pub const OPEN_UI: i32 = -1;

fn has(args: &[String], a: &str) -> bool {
    args.iter().any(|x| x.eq_ignore_ascii_case(a))
}

fn value<T: std::str::FromStr>(args: &[String], a: &str) -> Option<T> {
    let i = args.iter().position(|x| x.eq_ignore_ascii_case(a))?;
    args.get(i + 1)?.parse().ok()
}

fn fail(msg: &str) -> i32 {
    sys::message_box(msg);
    1
}

fn relaunch(args: &[String]) -> i32 {
    if sys::relaunch_elevated(args) { 0 } else { fail("VEYRO'nun çalışması için yönetici izni gerekiyor. İzin verilmedi.") }
}

const ORIGINAL_OPEN: &str = "Eski VEYRO sürümü açık. İkisi aynı anda çalışamaz; önce onda \"Tamamen kapat\" deyin.";

/// Eski araclar (UPT, VANTIX) ayni surucuyu ayni anda kullanamaz: VEYRO acilmaz.
fn legacy_running() -> Option<&'static str> {
    if sys::process_running(&["UniversalPacketTool.exe", "UPT.exe"]) {
        return Some("Eski Universal Packet Tool (UPT) açık. İkisi birlikte çalışamaz; önce onu kapatın.");
    }
    if sys::process_running(&["VANTIX.exe"]) {
        return Some("VANTIX açık. İkisi birlikte çalışamaz; önce onu kapatın.");
    }
    None
}

/// Kaldirici icin: WinDivert surucusunu kullanan baska bir program acik mi?
fn other_dpi_running() -> bool {
    legacy_running().is_some() || sys::process_running(&["goodbyedpi.exe"])
}

/// Windows ile baslarken (`--background`) uyari kutusu ACILMAZ: neden saklanir, pencere bir dahaki acilista bir kez
/// soyler. Elle acilista kutu gosterilir.
fn fail_start(background: bool, msg: &str) -> i32 {
    if !background {
        return fail(msg);
    }
    let (time, date) = log::local_time();
    let _ = std::fs::create_dir_all(log::data_dir());
    let _ = std::fs::write(log::data_dir().join(START_PROBLEM), format!("{date} {time}\n{msg}"));
    1
}

/// Son otomatik baslatma sorunu (pencere okuyup siler).
pub const START_PROBLEM: &str = "acilis-sorunu.txt";

/// Kaldirici (yonetici): sistemi VEYRO'dan onceki haline birakir.
fn cleanup() -> i32 {
    // Once calisan ornek kapanir: aksi halde gorevi yeniden olusturabilir veya dosyalari kilitler.
    instance::signal(instance::EXIT_EVENT);
    let t = std::time::Instant::now();
    while instance::running() && t.elapsed() < std::time::Duration::from_secs(8) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let stopped = !instance::running();
    let tasks_gone = autostart::remove_all();
    sys::flush_dns();
    // WinDivert surucusu ortaktir: baska bir program kullaniyorsa surucuye dokunma.
    if stopped && !sys::original_veyro_running() && !other_dpi_running() {
        sys::remove_idle_driver();
    }
    !(stopped && tasks_gone) as i32
}

pub fn run(args: &[String]) -> i32 {
    clock::init();
    let opt = Options {
        no_dns: has(args, "--no-dns"),
        voice_assist: has(args, "--voice-assist"),
        allow_quic: has(args, "--allow-quic"),
        log_file: has(args, "--log"),
        start_discord: has(args, "--start-discord"),
        strategy: value(args, "--strategy"),
        fake_ttl: value::<u8>(args, "--fake-ttl").filter(|t| (1..=64).contains(t)).unwrap_or(0),
    };

    if has(args, "--selftest") {
        return selftest::run(!has(args, "--offline"));
    }
    if has(args, "--cleanup") {
        return if sys::is_admin() { cleanup() } else { relaunch(args) };
    }
    if has(args, "--autostart-on") {
        return if sys::is_admin() { autostart::enable().map_or(1, |_| 0) } else { relaunch(args) };
    }
    if has(args, "--autostart-off") {
        return if sys::is_admin() { !autostart::disable() as i32 } else { relaunch(args) };
    }
    if has(args, "--quicklaunch-on") {
        return if sys::is_admin() { autostart::quick_launch::enable().map_or(1, |_| 0) } else { relaunch(args) };
    }
    // --exit: calisan VEYRO'yu temizce kapat (testler, betikler).
    if has(args, "--exit") {
        return if instance::signal(instance::EXIT_EVENT) == instance::Signal::NoAccess { relaunch(args) } else { 0 };
    }

    // --strategy-test DOSYA: tum yontemleri bu hatta sinar (yonetici; baska VEYRO kapali olmali). Ayar degistirmez.
    if let Some(out) = value::<String>(args, "--strategy-test") {
        return if sys::is_admin() { selftest::strategies(&out) } else { relaunch(args) };
    }

    // --engine-test DOSYA [--minutes N]: motoru arayuzsuz calistirip olcer (yonetici; baska VEYRO kapali olmali).
    if let Some(out) = value::<String>(args, "--engine-test") {
        return if sys::is_admin() { selftest::engine(&out, value(args, "--minutes").unwrap_or(10)) } else { relaunch(args) };
    }

    // Zaten calisiyor mu? Penceresini getir ve cik (ikinci tiklamada UAC sorulmaz).
    let background = has(args, "--background");
    if background && instance::running() {
        return 0; // otomatik baslatma: acik olanin penceresini one getirme, ikinci surec kalma
    }
    match instance::signal(instance::SHOW_EVENT) {
        instance::Signal::Sent => return 0,
        instance::Signal::NoAccess if !sys::is_admin() => {
            let mut a: Vec<String> = args.iter().filter(|a| *a != "--background").cloned().collect();
            a.push("--show".into());
            return relaunch(&a);
        }
        _ => {}
    }
    if has(args, "--show") && !sys::is_admin() {
        return 0;
    }

    // WinDivert yonetici ister. Kurulu kopya "bir kez izin" gorevini kullanir; yoksa UAC.
    if !sys::is_admin() {
        if args.is_empty() && autostart::quick_launch::try_run() {
            return 0;
        }
        return relaunch(args);
    }

    let Some(mutex) = instance::acquire_mutex() else {
        instance::signal(instance::SHOW_EVENT);
        return 0;
    };
    if let Some(m) = legacy_running() {
        return fail_start(background, m);
    }
    // Arka planda (oturum acilisi) uyari kutusu acilmaz: beklenir, orijinal kapaninca koruma baslar.
    let original = sys::original_veyro_running();
    if original && !background {
        return fail(ORIGINAL_OPEN);
    }
    if let Err(e) = windivert::api() {
        return fail_start(background, e);
    }

    if opt.log_file {
        log::enable_file();
    }
    log::init_health_log();
    sys::settings::load();

    // Olaylari arayuz dinler (ikinci tiklama, --exit); arayuz acmadan once var olmalilar.
    let (Some(show), Some(exit)) = (instance::create_event(instance::SHOW_EVENT), instance::create_event(instance::EXIT_EVENT)) else {
        return fail_start(background, "VEYRO başlatılamadı (olay nesneleri oluşturulamadı).");
    };
    std::mem::forget((mutex, show, exit)); // surec boyunca acik kalir

    // Koruma her seyden once: pencere baslatilmadan motorlar acilir (otomatik baslatmada kritik).
    let ctl = Controller::init(opt);
    let goodbye = !original && app::goodbye_blocks();
    ctl.set_conflict(if original { 1 } else if goodbye { 2 } else { 0 });
    if original {
        log::warn("Eski VEYRO sürümü açık; bu sürüm o kapanana kadar bekliyor.");
    }
    if goodbye {
        log::warn("GoodbyeDPI açık; ikisi aynı anda Discord bağlantısını bozabileceği için VEYRO o kapanana kadar bekliyor.");
    }
    if background {
        let _ = std::fs::remove_file(log::data_dir().join(START_PROBLEM)); // bu acilista basladi: eski sorun gecti
    }
    ctl.start_service();
    app::spawn_conflict_watch(ctl);
    std::thread::Builder::new().name("VX-Autostart".into()).spawn(autostart::refresh).ok();
    OPEN_UI
}
