//! Windows entegrasyonu: yonetici kontrolu, UAC ile yeniden baslatma, tek ornek, surec listesi, DNS onbellegi.

pub mod autostart;
pub mod hosts;
pub mod instance;
pub mod netwatch;
pub mod settings;
pub mod user;

use std::path::PathBuf;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_NOASYNC};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, SW_SHOWNORMAL};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("VEYRO.exe"))
}

pub fn exe_dir() -> PathBuf {
    exe_path().parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// C:\Windows\System32. Ortam degiskeninden degil Windows'tan: yonetici surecin calistiracagi yol degistirilemesin.
pub fn system_dir() -> PathBuf {
    let mut b = [0u16; 260];
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    if n == 0 || n >= b.len() { PathBuf::from(r"C:\Windows\System32") } else { PathBuf::from(String::from_utf16_lossy(&b[..n])) }
}

/// Program Files (64 bit) ve Program Files (x86): yalnizca yoneticiler yazabilir.
pub fn program_files() -> Vec<PathBuf> {
    use windows_sys::Win32::UI::Shell::{SHGetFolderPathW, CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86};
    [CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86]
        .into_iter()
        .filter_map(|id| {
            let mut b = [0u16; 260];
            let ok = unsafe { SHGetFolderPathW(std::ptr::null_mut(), id as i32, std::ptr::null_mut(), 0, b.as_mut_ptr()) } == 0;
            let n = b.iter().position(|&c| c == 0).unwrap_or(0);
            (ok && n > 3).then(|| PathBuf::from(String::from_utf16_lossy(&b[..n])))
        })
        .collect()
}

/// `sc query` ciktisindaki durum kodu (1 = durmus). Etiketler Windows diline gore degisir, satir sirasi degismez: ad, tur, durum.
fn service_state(out: &str) -> Option<char> {
    out.lines().filter(|l| l.contains(':')).nth(2)?.split(':').nth(1)?.trim().chars().next()
}

#[test]
fn service_state_is_read_in_any_language() {
    let en = "\r\nSERVICE_NAME: WinDivert \r\n        TYPE               : 1  KERNEL_DRIVER  \r\n        STATE              : 4  RUNNING \r\n     (STOPPABLE)\r\n        WIN32_EXIT_CODE    : 0  (0x0)\r\n";
    assert_eq!(service_state(en), Some('4'));
    assert_eq!(service_state(&en.replace("STATE ", "STATUS").replace("4  RUNNING", "1  BEENDET")), Some('1'));
    assert_eq!(service_state("[SC] EnumQueryServicesStatus:OpenService FAILED 1060:\r\n\r\nThe specified service does not exist.\r\n"), None);
}

/// Kullanilmayan WinDivert surucu kaydini kaldirir. Surucu baska bir programca aciksa Windows onu durdurmaz ve kayit kalir.
pub fn remove_idle_driver() {
    use std::os::windows::process::CommandExt;
    let sc = |verb: &str| {
        let o = std::process::Command::new(system_dir().join("sc.exe")).args([verb, "WinDivert"]).creation_flags(0x0800_0000).output();
        o.map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned())).unwrap_or_default()
    };
    sc("stop");
    let state = || service_state(&sc("query").1);
    for _ in 0..25 {
        match state() {
            Some('1') => return drop(sc("delete")),
            None => return, // kayit zaten yok
            _ => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Varsayilan ag gecidinin donanim adresi (ARP). Yalnizca "ayni ag mi?" karsilastirmasi icin; saklanmaz, yazilmaz.
pub fn gateway_mac() -> Option<u64> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute, SendARP, MIB_IPFORWARDROW};
    unsafe {
        let mut r: MIB_IPFORWARDROW = std::mem::zeroed();
        if GetBestRoute(u32::from_ne_bytes([1, 1, 1, 1]), 0, &mut r) != 0 || r.dwForwardNextHop == 0 {
            return None;
        }
        let (mut mac, mut len) = ([0u8; 8], 6u32);
        (SendARP(r.dwForwardNextHop, 0, mac.as_mut_ptr().cast(), &mut len) == 0 && len == 6).then(|| u64::from_ne_bytes(mac))
    }
}

pub fn raise_thread_priority() {
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

pub fn message_box(text: &str) {
    let t = wide(text);
    let c = wide("VEYRO");
    unsafe {
        MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
    }
}

pub fn quote_args(args: &[String]) -> String {
    args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" ")
}

/// UAC ile yonetici olarak yeniden baslatir. Kullanici reddederse `false`.
pub fn relaunch_elevated(args: &[String]) -> bool {
    let exe = wide(&exe_path().to_string_lossy());
    let params = wide(&quote_args(args));
    let verb = wide("runas");
    let dir = wide(&exe_dir().to_string_lossy());
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = params.as_ptr();
        info.lpDirectory = dir.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        ShellExecuteExW(&mut info) != 0
    }
}

/// Orijinal (C#) VEYRO calisiyor mu? Tek-ornek mutex'i ile anlasilir (surec adi ayni oldugu icin ad yetmez).
pub fn original_veyro_running() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::OpenMutexW;
    let h = unsafe { OpenMutexW(0x0010_0000, 0, wide(r"Global\VEYRO.Instance").as_ptr()) };
    if h.is_null() {
        return false;
    }
    unsafe { CloseHandle(h) };
    true
}

/// Belirtilen adlardan (ornek "Discord.exe") calisan surec var mi? Buyuk/kucuk harf duyarsiz.
pub fn process_running(names: &[&str]) -> bool {
    process_ids(names).next().is_some()
}

pub fn process_ids(names: &[&str]) -> impl Iterator<Item = u32> {
    let mut found = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return found.into_iter();
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let me = std::process::id();
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let exe = String::from_utf16_lossy(&e.szExeFile[..len]);
                if e.th32ProcessID != me && names.iter().any(|n| n.eq_ignore_ascii_case(&exe)) {
                    found.push(e.th32ProcessID);
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    found.into_iter()
}

/// Windows DNS istemci onbellegini temizler (kalici degisiklik yok).
pub fn flush_dns() -> bool {
    unsafe {
        let lib = LoadLibraryExW(wide("dnsapi.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {
            return false;
        }
        match GetProcAddress(lib, c"DnsFlushResolverCache".as_ptr().cast()) {
            Some(f) => {
                let f: unsafe extern "system" fn() -> i32 = std::mem::transmute(f);
                f() != 0
            }
            None => false,
        }
    }
}

/// Discord'un resmi istemcisi, VEYRO hazir olduktan SONRA ve normal kullanici yetkisiyle (explorer uzerinden) baslatilir.
pub fn start_discord() -> bool {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    let candidates = [
        appdata.join(r"Microsoft\Windows\Start Menu\Programs\Discord Inc\Discord.lnk"),
        std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join(r"Desktop\Discord.lnk"),
        PathBuf::from(r"C:\Users\Public\Desktop\Discord.lnk"),
    ];
    let Some(lnk) = candidates.iter().find(|p| p.exists()) else { return false };
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    std::process::Command::new(format!(r"{windir}\explorer.exe")).arg(lnk).spawn().is_ok()
}

pub fn discord_running() -> bool {
    process_running(&["Discord.exe"])
}

/// Ozel bellek (MB) - kaynak izleme icin.
pub fn private_mb() -> u64 {
    private_kb() / 1024
}

pub fn private_kb() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), c.cb) != 0 {
            (c.PrivateUsage / 1024) as u64
        } else {
            0
        }
    }
}

/// Internete giden bir yol var mi? (1.1.1.1 icin en iyi arayuz). Ag yokken (acilis) `false`. Cok ucuz.
pub fn network_up() -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;
    let mut idx = 0u32;
    let dst = u32::from_ne_bytes([1, 1, 1, 1]);
    unsafe { GetBestInterface(dst, &mut idx) == 0 }
}
