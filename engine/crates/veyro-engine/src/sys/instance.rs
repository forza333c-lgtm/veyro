//! Tek ornek: genel mutex + "Goster" / "Cik" olaylari. Ikinci tiklama UAC sormadan pencereyi geri getirir.
//! Olaylar, oturum acmis etkilesimli kullanicinin (yonetici olmayan) tetikleyebilecegi guvenlikle olusturulur.

use super::wide;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE};

pub const SHOW_EVENT: &str = r"Local\VEYRO-RS.Show";
/// Butun oturumlar icin ortak: kurulum ve kaldirma, baska kullanicinin oturumunda acik kalan ornegi de kapatabilsin.
pub const EXIT_EVENT: &str = r"Global\VEYRO-RS.Exit";
pub const MUTEX: &str = r"Global\VEYRO-RS.Instance";

pub struct Owned(pub HANDLE);
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Signal {
    NotRunning,
    Sent,
    NoAccess,
}

pub fn signal(name: &str) -> Signal {
    unsafe {
        let name = wide(name); // GetLastError'dan once serbest birakilmasin
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if h.is_null() {
            return if GetLastError() == ERROR_ACCESS_DENIED { Signal::NoAccess } else { Signal::NotRunning };
        }
        SetEvent(h);
        CloseHandle(h);
        Signal::Sent
    }
}

/// Ilk ornekse mutex'i dondurur; zaten calisan varsa `None`.
pub fn acquire_mutex() -> Option<Owned> {
    unsafe {
        let name = wide(MUTEX); // GetLastError'dan once serbest birakilmasin
        let h = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if h.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return None;
        }
        Some(Owned(h))
    }
}

/// Bu surumun calisan bir ornegi var mi?
pub fn running() -> bool {
    use windows_sys::Win32::System::Threading::OpenMutexW;
    let name = wide(MUTEX);
    unsafe {
        let h = OpenMutexW(0x0010_0000, 0, name.as_ptr());
        if h.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(h);
        true
    }
}

/// Otomatik sifirlanan olay: SYSTEM/Yoneticiler tam. Gosterme olayini etkilesimli kullanicilar da tetikleyebilir
/// (SYNCHRONIZE|MODIFY_STATE); kapatma olayini yalnizca yoneticiler.
pub fn create_event(name: &str) -> Option<Owned> {
    unsafe {
        let sddl = wide(if name == EXIT_EVENT { "D:(A;;GA;;;SY)(A;;GA;;;BA)" } else { "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100002;;;IU)" });
        let mut sd = std::ptr::null_mut();
        let mut sa: SECURITY_ATTRIBUTES = std::mem::zeroed();
        sa.nLength = std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32;
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) != 0 {
            sa.lpSecurityDescriptor = sd;
        }
        let h = CreateEventW(if sd.is_null() { std::ptr::null() } else { &sa }, 0, 0, wide(name).as_ptr());
        if !sd.is_null() {
            windows_sys::Win32::Foundation::LocalFree(sd);
        }
        if h.is_null() { None } else { Some(Owned(h)) }
    }
}

/// 0 = goster, 1 = cik, None = zaman asimi.
pub fn wait_any(show: &Owned, exit: &Owned, timeout_ms: u32) -> Option<usize> {
    let hs = [show.0, exit.0];
    let r = unsafe { WaitForMultipleObjects(2, hs.as_ptr(), 0, timeout_ms) };
    match r {
        x if x == WAIT_OBJECT_0 => Some(0),
        x if x == WAIT_OBJECT_0 + 1 => Some(1),
        _ => None,
    }
}
