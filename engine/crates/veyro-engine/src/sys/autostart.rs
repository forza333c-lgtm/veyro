//! "Windows acilinca baslat": oturum acilisinda en yuksek yetkiyle calisan bir Gorev Zamanlayici gorevi,
//! UAC sorulmaz, pencere acilmaz (`--background`). Yalnizca kullanici acinca olusturulur.
//!
//! ORIJINALE GORE: gorev onceligi 5 yerine 4 (normalin ustu, G/C dahil), "ag gelince baslat" beklemesi YOK:
//! VEYRO hemen acilir, motorlari ag hazir olmadan kurar ve DoH'u ag geldigi an kendisi tazeler.
//! Boylece oturum acilisinda otomatik baslayan Discord'un ilk baglantilari zaten korunur.

use super::user;
use crate::sync::LockExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// Her kullanicinin kendi gorevi vardir: `VEYRO-RS-<SID>`. Ortak ad, ikinci kullanici acinca birincininkini silerdi.
const PREFIX: &str = "VEYRO-RS-";
const QUICK_PREFIX: &str = "VEYRO-RS-Baslat-";
/// Onceki surumlerin ortak adlari (yalnizca bize aitse devralinir).
const LEGACY: &str = "VEYRO-RS";
const LEGACY_QUICK: &str = "VEYRO-RS-Baslat";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn schtasks(args: &[&str]) -> i32 {
    schtasks_out(args).0
}

/// Cikis kodu ve hata metni (stderr; bos ise stdout).
pub fn schtasks_out(args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(crate::sys::system_dir().join("schtasks.exe"));
    cmd.args(args);
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.output() {
        Ok(o) => {
            let pick = if o.stderr.iter().any(|b| !b.is_ascii_whitespace()) { &o.stderr } else { &o.stdout };
            (o.status.code().unwrap_or(-1), oem_to_string(pick).trim().to_owned())
        }
        Err(e) => (-1, e.to_string()),
    }
}

/// schtasks konsol kod sayfasinda (OEM, Turkce'de 857) yazar.
fn oem_to_string(b: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
    if b.is_empty() {
        return String::new();
    }
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, 0, b.as_ptr(), b.len() as i32, std::ptr::null_mut(), 0) };
    if n <= 0 {
        return String::from_utf8_lossy(b).into_owned();
    }
    let mut w = vec![0u16; n as usize];
    unsafe { MultiByteToWideChar(CP_OEMCP, 0, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), n) };
    String::from_utf16_lossy(&w)
}

pub fn exists(name: &str) -> bool {
    schtasks(&["/Query", "/TN", name]) == 0
}

/// Gorevin ayrintisi; gorev yoksa `None`.
fn query(name: &str) -> Option<String> {
    let (rc, xml) = schtasks_out(&["/Query", "/TN", name, "/XML"]);
    (rc == 0).then(|| xml.replace('\0', ""))
}

/// Bu hesabin otomatik baslatma gorevi (varsa onceki surumun ortak adiyla) ve ayrintisi.
fn mine(sid: &str) -> Option<(String, String)> {
    let name = format!("{PREFIX}{sid}");
    if let Some(xml) = query(&name) {
        return Some((name, xml));
    }
    query(LEGACY).filter(|xml| owned_by(xml, sid, &account())).map(|xml| (LEGACY.into(), xml))
}

/// Gorev bu hesapla mi calisiyor? (tetikleyicinin hesabi sayilmaz) Windows hesabi SID veya ad olarak yazabilir.
fn owned_by(xml: &str, sid: &str, account: &str) -> bool {
    let principal = xml.split("<Principals>").nth(1).and_then(|r| r.split("</Principals>").next()).unwrap_or_default();
    principal.split("<UserId>").nth(1).and_then(|r| r.split("</UserId>").next()).is_some_and(|u| {
        let u = u.trim();
        u.eq_ignore_ascii_case(sid) || u.to_lowercase() == xml_escape(account).to_lowercase()
    })
}

/// Gorev Windows'tan elle devre disi birakilmamis mi? (gorevin veya tetikleyicinin kendisi)
fn switched_on(xml: &str) -> bool {
    !xml.contains("<Enabled>false</Enabled>")
}

pub fn is_enabled() -> bool {
    user::process_sid().and_then(|s| mine(&s)).is_some_and(|(_, xml)| switched_on(&xml))
}

fn account() -> String {
    let v = |k| std::env::var(k).unwrap_or_default();
    format!(r"{}\{}", v("USERDOMAIN"), v("USERNAME"))
}

/// Gorevin ait olacagi hesap. Gorev bu hesap oturum acinca calisir; ekrandaki kullanici baska biriyse (izin baska bir
/// yoneticinin parolasiyla verildi) gorev hicbir zaman calismazdi: sessizce "acik" gorunmek yerine soylenir.
fn owner() -> Result<String, String> {
    let me = user::process_sid().ok_or("Windows hesabı okunamadı.")?;
    let other = match (user::session_sid(), user::session_account()) {
        (Some(s), _) => s != me,
        (None, Some(name)) => name.to_lowercase() != account().to_lowercase(), // etki alanina ulasilamiyor olabilir
        (None, None) => false,
    };
    if other {
        return Err("Bu Windows hesabı yönetici değil. Otomatik başlatma yalnızca yönetici hesabında çalışır; VEYRO'yu oturum açınca elle başlatın.".into());
    }
    Ok(me)
}

/// `schtasks /Query /FO CSV /NH` ciktisindan VEYRO-RS gorevleri (butun kullanicilar).
fn our_tasks(csv: &str) -> Vec<String> {
    let mut v: Vec<String> = csv
        .lines()
        .filter_map(|l| l.trim().strip_prefix("\"\\")?.split('"').next())
        .filter(|n| *n == LEGACY || *n == LEGACY_QUICK || n.starts_with("VEYRO-RS-S-1-") || n.starts_with("VEYRO-RS-Baslat-S-1-"))
        .map(str::to_owned)
        .collect();
    v.dedup();
    v
}

fn list_tasks() -> Option<Vec<String>> {
    let (rc, csv) = schtasks_out(&["/Query", "/FO", "CSV", "/NH"]);
    (rc == 0).then(|| our_tasks(&csv))
}

fn delete(name: &str) -> bool {
    schtasks(&["/Delete", "/TN", name, "/F"]) == 0
}

pub fn task_xml(description: &str, exe: &str, arguments: &str, logon_trigger: bool, user: &str) -> String {
    let dir = std::path::Path::new(exe).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let triggers = if logon_trigger {
        format!("<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{}</UserId></LogonTrigger></Triggers>", xml_escape(user))
    } else {
        String::new()
    };
    let args = if arguments.is_empty() { String::new() } else { format!("<Arguments>{}</Arguments>", xml_escape(arguments)) };
    // Oturum acilisinda Windows VEYRO'yu baslatamazsa bir dakika sonra BIR KEZ daha dener; sonra durur (dongu yok).
    let retry = if logon_trigger { "\n    <RestartOnFailure><Interval>PT1M</Interval><Count>1</Count></RestartOnFailure>" } else { "" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>{desc}</Description></RegistrationInfo>
  {triggers}
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>{retry}
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command>{args}<WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>"#,
        desc = xml_escape(description),
        user = xml_escape(user),
        exe = xml_escape(exe),
        dir = xml_escape(&dir),
        retry = retry,
    )
}

/// `sid`: gorevin sahibi ve (varsa) tetikleyici hesabi.
pub fn create_task(name: &str, sid: &str, description: &str, exe: &str, arguments: &str, logon_trigger: bool) -> Result<(), String> {
    let xml = task_xml(description, exe, arguments, logon_trigger, sid);
    // GUVENLIK: gorev dosyasi, exe'nin durdugu korumali klasore yazilir. Gecici klasorde olsaydi yetkisiz bir program, schtasks
    // okumadan once icerigini degistirip yonetici yetkisiyle calisan bir gorev olusturabilirdi.
    let dir = Path::new(exe).parent().filter(|_| is_under(Path::new(exe), &crate::sys::program_files())).ok_or("VEYRO korumalı bir klasörde değil.")?;
    let path = dir.join(format!("veyro-task-{}-{}.xml", std::process::id(), crate::clock::now_ms()));
    // schtasks UTF-16 LE (BOM'lu) bekler.
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let (rc, msg) = schtasks_out(&["/Create", "/TN", name, "/XML", &path.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(&path);
    if rc == 0 {
        Ok(())
    } else {
        crate::log::error(format!("Görev oluşturulamadı ({name}, schtasks {rc}): {msg}"));
        Err(if msg.is_empty() { format!("Görev oluşturulamadı (schtasks {rc}).") } else { format!("Görev oluşturulamadı: {msg}") })
    }
}

// GUVENLIK: gorev en yuksek yetkiyle ve UAC sormadan calisir. Bu yuzden yalnizca yoneticilerin yazabildigi Program Files
// altina KURULU VEYRO icin olusturulur; aksi halde yetkisiz bir program exe'yi degistirip yonetici yetkisi alabilirdi.
// VEYRO kendini oraya kopyalamaz: yerlestirmek kurulum paketinin isidir.
/// exe, bu klasorlerden birinin altinda mi? (buyuk/kucuk harf duyarsiz, klasor sinirinda)
fn is_under(exe: &Path, roots: &[PathBuf]) -> bool {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    !exe.components().any(|c| c == std::path::Component::ParentDir)
        && roots.iter().any(|r| low(exe).starts_with(&(low(r).trim_end_matches('\\').to_owned() + "\\")))
}

/// Gorev ve korumali kopya islemleri ayni anda yapilmaz (acilistaki yenileme ile kullanicinin kapatmasi carpismasin).
static TASK_LOCK: Mutex<()> = Mutex::new(());

const NOT_INSTALLED: &str = "Bu ayar yalnızca bilgisayara kurulu VEYRO'da çalışır (Program Files klasöründe). Bu deneme kopyası kurulu değil.";

/// Gorevin calistiracagi exe: yalnizca kurulu kopyanin kendisi.
fn protected_exe() -> Result<PathBuf, String> {
    let exe = crate::sys::exe_path();
    if is_under(&exe, &crate::sys::program_files()) { Ok(exe) } else { Err(NOT_INSTALLED.into()) }
}

/// Otomatik baslatma aciksa ve bu kurulu kopyaysa: gorev baska bir yolu gosteriyorsa veya onceki surumun ortak adini
/// tasiyorsa yeniler. Elle devre disi birakilmis goreve dokunmaz; kurulu olmayan kopya hicbir sey degistirmez.
pub fn refresh() {
    let Ok(exe) = protected_exe() else { return };
    let _one = TASK_LOCK.locked();
    let Some(sid) = user::process_sid() else { return };
    let Some((name, xml)) = mine(&sid).filter(|(_, xml)| switched_on(xml)) else { return };
    // 2.5.2'den once olusturulan gorevde ikinci deneme yok: o da yenilenir.
    if name != LEGACY && runs(&xml, &exe) && xml.contains("<RestartOnFailure>") {
        return;
    }
    if let Err(e) = create(&sid, &exe) {
        crate::log::warn(format!("Otomatik başlatma güncellenemedi: {e}"));
    }
}

/// Gorev tam olarak bu exe'yi mi calistiriyor?
fn runs(xml: &str, exe: &Path) -> bool {
    let cmd = xml.split("<Command>").nth(1).and_then(|r| r.split("</Command>").next()).unwrap_or_default();
    cmd.replace("&quot;", "\"").trim().trim_matches('"').to_lowercase() == xml_escape(&exe.to_string_lossy()).to_lowercase()
}

pub fn enable() -> Result<(), String> {
    let _one = TASK_LOCK.locked();
    let exe = protected_exe()?;
    create(&owner()?, &exe)
}

fn create(sid: &str, exe: &Path) -> Result<(), String> {
    create_task(
        &format!("{PREFIX}{sid}"),
        sid,
        "VEYRO: Windows açılınca arka planda görünmeden başlatır. VEYRO ayarlarından kapatılabilir.",
        &exe.to_string_lossy(),
        "--background",
        true,
    )?;
    // Yenisi olustuktan SONRA eskisi silinir: arada otomatik baslatmasiz kalinmaz.
    if query(LEGACY).is_some_and(|xml| owned_by(&xml, sid, &account())) {
        delete(LEGACY);
    }
    Ok(())
}

/// Bu kullanicinin otomatik baslatmasini kapatir; baska kullanicilarinkine dokunmaz.
pub fn disable() -> bool {
    let _one = TASK_LOCK.locked();
    let Some(sid) = user::process_sid() else { return false };
    while let Some((name, _)) = mine(&sid) {
        if !delete(&name) {
            return false;
        }
    }
    // Sorgu hatasi da "gorev yok" gibi gorunur: listeyle dogrulanmadan kapandi denmez.
    if list_tasks().is_none_or(|t| t.contains(&format!("{PREFIX}{sid}"))) {
        return false;
    }
    true
}

/// Kaldirici: butun kullanicilarin gorevleri.
/// Yeniden sorgulayip hicbiri kalmadiysa `true`.
pub fn remove_all() -> bool {
    let _one = TASK_LOCK.locked();
    for t in list_tasks().unwrap_or_default() {
        delete(&t);
    }
    list_tasks().is_some_and(|t| t.is_empty())
}

/// "Yonetici iznini yalnizca bir kez sor": tetikleyicisiz, istege bagli gorev. Yalnizca Program Files altina
/// kurulu kopya icin (oraya yalnizca yoneticiler yazabilir).
pub mod quick_launch {
    use super::*;

    pub fn is_installed_copy() -> bool {
        is_under(&crate::sys::exe_path(), &crate::sys::program_files())
    }

    pub fn enable() -> Result<(), String> {
        if !is_installed_copy() {
            return Err("Yalnızca Program Files altına kurulu VEYRO için.".into());
        }
        let sid = owner()?;
        create_task(
            &format!("{QUICK_PREFIX}{sid}"),
            &sid,
            "VEYRO: kısayola tıklanınca VEYRO'yu her seferinde yönetici izni sormadan açar. Diğer programları etkilemez.",
            &crate::sys::exe_path().to_string_lossy(),
            "",
            false,
        )
    }

    pub fn try_run() -> bool {
        is_installed_copy() && user::process_sid().is_some_and(|sid| schtasks(&["/Run", "/TN", &format!("{QUICK_PREFIX}{sid}")]) == 0)
    }
}
