//! Windows kullanicilarinin kimligi (SID). Ad yerine SID: ad degisebilir, baska dilde veya baska hesapla ayni olabilir.

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, LookupAccountNameW, TokenUser, PSID, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::System::RemoteDesktop::{WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName, WTS_CURRENT_SESSION, WTS_INFO_CLASS};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// # Safety
/// `p` sifirla biten gecerli bir UTF-16 metin olmali.
unsafe fn from_wide(p: *const u16) -> String {
    let n = (0..).take_while(|i| *p.add(*i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

/// # Safety
/// `sid` gecerli bir SID olmali.
unsafe fn sid_text(sid: PSID) -> Option<String> {
    let mut s = std::ptr::null_mut();
    if ConvertSidToStringSidW(sid, &mut s) == 0 || s.is_null() {
        return None;
    }
    let t = from_wide(s);
    LocalFree(s.cast());
    Some(t)
}

/// Bu surecin hesabi.
pub fn process_sid() -> Option<String> {
    // SAFETY: tampon 8 bayt hizali ve bildirilen boyutta; SID tamponun icini gosterir ve tampon yasarken okunur.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0u64; 64];
        let mut len = 0;
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        sid_text((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// Ekranin basindaki (oturumu acmis) hesabin adi: `ALAN\ad`.
pub fn session_account() -> Option<String> {
    let info = |class: WTS_INFO_CLASS| -> Option<String> {
        // SAFETY: basarida donen metin sifirla biter ve WTSFreeMemory ile birakilir.
        unsafe {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            if WTSQuerySessionInformationW(std::ptr::null_mut(), WTS_CURRENT_SESSION, class, &mut p, &mut n) == 0 || p.is_null() {
                return None;
            }
            let t = from_wide(p);
            WTSFreeMemory(p.cast());
            Some(t).filter(|t| !t.is_empty())
        }
    };
    Some(format!(r"{}\{}", info(WTSDomainName)?, info(WTSUserName)?))
}

/// Ayni hesabin kimligi. Baska bir yoneticinin parolasiyla izin verildiyse `process_sid`'den farklidir.
pub fn session_sid() -> Option<String> {
    let account = crate::sys::wide(&session_account()?);
    // SAFETY: tamponlarin boyutlari dogru bildirilir (SID bayt, alan adi karakter cinsinden).
    unsafe {
        let (mut sid, mut sid_len) = ([0u64; 16], 128u32);
        let (mut dom, mut dom_len, mut kind) = ([0u16; 256], 256u32, 0);
        let ok = LookupAccountNameW(std::ptr::null(), account.as_ptr(), sid.as_mut_ptr().cast(), &mut sid_len, dom.as_mut_ptr(), &mut dom_len, &mut kind);
        if ok == 0 {
            None
        } else {
            sid_text(sid.as_mut_ptr().cast())
        }
    }
}
