//! WinDivert 2.2 (x64) baglayicisi. DLL calisma aninda exe klasorunden yuklenir: eksikse program acik bir
//! mesajla durur (cokmez). Yalnizca kullanilan fonksiyonlar baglanir.
//!
//! WINDIVERT_ADDRESS (2.x) 80 bayttir: INT64 Timestamp; UINT32 bit alani (Layer:8, Event:8, Sniffed:1,
//! Outbound:1, Loopback:1, Impostor:1, IPv6:1, IPChecksum:1, TCPChecksum:1, UDPChecksum:1); UINT32; birlik[64].

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};

pub const LAYER_NETWORK: u32 = 0;
pub const FLAG_SNIFF: u64 = 0x0001;
pub const FLAG_DROP: u64 = 0x0002;
/// Yeni paket alma; kuyruktakiler okunup gonderilebilir, kuyruk bitince recv 232 doner.
pub const SHUTDOWN_RECV: u32 = 0x1;
/// En buyuk paket: IPv6 basligi (40) + 65535 bayt yuk (WINDIVERT_MTU_MAX).
pub const MAX_PACKET: usize = 40 + 65535;
pub const PARAM_QUEUE_LENGTH: u32 = 0;
pub const PARAM_QUEUE_TIME: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Address {
    pub timestamp: i64,
    pub bits: u32,
    pub reserved2: u32,
    pub data: [u8; 64],
}

impl Default for Address {
    fn default() -> Self {
        Address { timestamp: 0, bits: 0, reserved2: 0, data: [0; 64] }
    }
}

const OUTBOUND_BIT: u32 = 1 << 17;

impl Address {
    pub fn outbound(&self) -> bool {
        self.bits & OUTBOUND_BIT != 0
    }
    pub fn set_outbound(&mut self, v: bool) {
        if v {
            self.bits |= OUTBOUND_BIT
        } else {
            self.bits &= !OUTBOUND_BIT
        }
    }
    pub fn if_idx(&self) -> u32 {
        u32::from_le_bytes([self.data[0], self.data[1], self.data[2], self.data[3]])
    }
}

const _: () = assert!(std::mem::size_of::<Address>() == 80);

type OpenFn = unsafe extern "C" fn(*const c_char, u32, i16, u64) -> HANDLE;
type RecvFn = unsafe extern "C" fn(HANDLE, *mut c_void, u32, *mut u32, *mut Address) -> i32;
type SendFn = unsafe extern "C" fn(HANDLE, *const c_void, u32, *mut u32, *const Address) -> i32;
type ShutdownFn = unsafe extern "C" fn(HANDLE, u32) -> i32;
type CloseFn = unsafe extern "C" fn(HANDLE) -> i32;
type SetParamFn = unsafe extern "C" fn(HANDLE, u32, u64) -> i32;
type ChecksumFn = unsafe extern "C" fn(*mut c_void, u32, *mut Address, u64) -> i32;
type CompileFn = unsafe extern "C" fn(*const c_char, u32, *mut c_char, u32, *mut *const c_char, *mut u32) -> i32;

pub struct Api {
    open: OpenFn,
    recv: RecvFn,
    send: SendFn,
    shutdown: ShutdownFn,
    close: CloseFn,
    set_param: SetParamFn,
    checksum: ChecksumFn,
    compile: CompileFn,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

pub const REQUIRED_FILES: [&str; 2] = ["WinDivert.dll", "WinDivert64.sys"];

fn load() -> Result<Api, String> {
    let dir = crate::sys::exe_dir();
    for f in REQUIRED_FILES {
        if !dir.join(f).exists() {
            return Err(format!("{f} bulunamadı. VEYRO'yu yeniden kurun (dosya exe ile aynı klasörde olmalı)."));
        }
    }
    let path = crate::sys::wide(&dir.join("WinDivert.dll").to_string_lossy());
    unsafe {
        let lib = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
        if lib.is_null() {
            return Err(format!("WinDivert.dll yüklenemedi (hata {}). 64 bit WinDivert 2.2 gerekir.", GetLastError()));
        }
        macro_rules! sym {
            ($name:literal) => {{
                match GetProcAddress(lib, concat!($name, "\0").as_ptr()) {
                    Some(p) => std::mem::transmute(p),
                    None => return Err(format!("WinDivert.dll içinde {} yok: sürüm 2.2 olmalı.", $name)),
                }
            }};
        }
        Ok(Api {
            open: sym!("WinDivertOpen"),
            recv: sym!("WinDivertRecv"),
            send: sym!("WinDivertSend"),
            shutdown: sym!("WinDivertShutdown"),
            close: sym!("WinDivertClose"),
            set_param: sym!("WinDivertSetParam"),
            checksum: sym!("WinDivertHelperCalcChecksums"),
            compile: sym!("WinDivertHelperCompileFilter"),
        })
    }
}

pub fn api() -> Result<&'static Api, &'static str> {
    API.get_or_init(load).as_ref().map_err(|e| e.as_str())
}

/// Ham WinDivert tanitici. Kapatma yalnizca sahibi motor thread'i tarafindan yapilir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle(pub isize);

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Handle {
    pub const INVALID: Handle = Handle(-1);
    pub fn is_valid(self) -> bool {
        self.0 != -1 && self.0 != 0
    }
    fn raw(self) -> HANDLE {
        self.0 as HANDLE
    }
}

/// Motorun surucuden bekledigi islemler. Gercek surucu `Api`dir; testler sahte surucu kullanir.
pub trait Driver: Send + Sync {
    fn check_filter(&self, filter: &str) -> Result<(), String>;
    fn open(&self, filter: &str, priority: i16, flags: u64) -> Result<Handle, u32>;
    fn recv(&self, h: Handle, buf: &mut [u8], addr: &mut Address) -> Result<usize, u32>;
    /// Saglama toplamlarini doldurur ve gonderir.
    fn send(&self, h: Handle, pkt: &mut [u8], addr: &mut Address) -> bool;
    /// Paketi oldugu gibi gonderir (saglama toplamlari zaten hazir veya bilerek bozuk).
    fn send_raw(&self, h: Handle, pkt: &[u8], addr: &Address) -> bool;
    fn calc_checksums(&self, pkt: &mut [u8], addr: &mut Address);
    /// Yeni paket alimini keser. `false`: basarisiz.
    fn shutdown_recv(&self, h: Handle) -> bool;
    fn close(&self, h: Handle);
    fn set_param(&self, h: Handle, param: u32, value: u64);
}

impl Driver for Api {
    fn open(&self, filter: &str, priority: i16, flags: u64) -> Result<Handle, u32> {
        let f = CString::new(filter).map_err(|_| 87u32)?;
        let h = unsafe { (self.open)(f.as_ptr(), LAYER_NETWORK, priority, flags) };
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            Err(unsafe { GetLastError() })
        } else {
            Ok(Handle(h as isize))
        }
    }

    /// `Ok(len)` veya Win32 hata kodu (232 = kapatildi / shutdown).
    fn recv(&self, h: Handle, buf: &mut [u8], addr: &mut Address) -> Result<usize, u32> {
        let mut len = 0u32;
        let ok = unsafe { (self.recv)(h.raw(), buf.as_mut_ptr().cast(), buf.len() as u32, &mut len, addr) };
        if ok != 0 { Ok(len as usize) } else { Err(unsafe { GetLastError() }) }
    }

    /// Saglama toplamlarini doldurur ve gonderir.
    fn send(&self, h: Handle, pkt: &mut [u8], addr: &mut Address) -> bool {
        unsafe {
            (self.checksum)(pkt.as_mut_ptr().cast(), pkt.len() as u32, addr, 0);
            (self.send)(h.raw(), pkt.as_ptr().cast(), pkt.len() as u32, std::ptr::null_mut(), addr) != 0
        }
    }

    fn calc_checksums(&self, pkt: &mut [u8], addr: &mut Address) {
        unsafe {
            (self.checksum)(pkt.as_mut_ptr().cast(), pkt.len() as u32, addr, 0);
        }
    }

    fn send_raw(&self, h: Handle, pkt: &[u8], addr: &Address) -> bool {
        unsafe { (self.send)(h.raw(), pkt.as_ptr().cast(), pkt.len() as u32, std::ptr::null_mut(), addr) != 0 }
    }

    fn shutdown_recv(&self, h: Handle) -> bool {
        unsafe { (self.shutdown)(h.raw(), SHUTDOWN_RECV) != 0 }
    }

    fn close(&self, h: Handle) {
        unsafe {
            (self.close)(h.raw());
        }
    }

    fn set_param(&self, h: Handle, param: u32, value: u64) {
        unsafe {
            (self.set_param)(h.raw(), param, value);
        }
    }

    /// Filtre derlenebilir mi? `Err(mesaj)` ile neden derlenemedigi.
    fn check_filter(&self, filter: &str) -> Result<(), String> {
        let f = CString::new(filter).map_err(|_| "NUL".to_string())?;
        let mut err: *const c_char = std::ptr::null();
        let mut pos = 0u32;
        let ok = unsafe { (self.compile)(f.as_ptr(), LAYER_NETWORK, std::ptr::null_mut(), 0, &mut err, &mut pos) };
        if ok != 0 {
            Ok(())
        } else {
            let msg = if err.is_null() { "?".into() } else { unsafe { CStr::from_ptr(err) }.to_string_lossy().into_owned() };
            Err(format!("{msg} (konum {pos})"))
        }
    }
}

pub fn describe_open_error(err: u32) -> String {
    match err {
        2 => "WinDivert64.sys bulunamadı (exe ile aynı klasörde olmalı)".into(),
        5 => "Erişim reddedildi: yönetici olarak çalıştırın".into(),
        87 => "Geçersiz filtre/parametre".into(),
        577 => "Sürücü imzası doğrulanamadı (Güvenli Önyükleme / sürücü imza ilkesi)".into(),
        654 => "Başka bir WinDivert sürümü yüklü (GoodbyeDPI vb. açık olabilir); bilgisayarı yeniden başlatın".into(),
        1060 => "WinDivert servisi kurulamadı".into(),
        1275 => "Sürücü yüklenmesi engellendi (antivirüs veya Windows politikası)".into(),
        1753 => "Base Filtering Engine servisi çalışmıyor (açılışta henüz başlamamış olabilir)".into(),
        _ => format!("WinDivertOpen hata kodu {err}"),
    }
}
