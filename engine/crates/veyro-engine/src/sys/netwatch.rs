//! Ag degisimini yoklamadan, aninda algilar: Windows bir adres eklendiginde/silindiginde haber verir (Wi-Fi kopup gelmesi,
//! baska aga gecis, VPN, uykudan uyanma). Bir saniyeden kisa kopmalar da gorulur.

use crate::sync::Pulse;
use std::ffi::c_void;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::NetworkManagement::IpHelper::{MibAddInstance, MibDeleteInstance, NotifyUnicastIpAddressChange, MIB_NOTIFICATION_TYPE, MIB_UNICASTIPADDRESS_ROW};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC};

static CHANGES: Pulse = Pulse::new();
static REGISTERED: OnceLock<bool> = OnceLock::new();

/// Her adres degisiminde artan sayac.
pub fn changes() -> &'static Pulse {
    &CHANGES
}

/// Yalnizca bu bilgisayarda/yerel baglantida gecerli adresler (loopback, 169.254/16, fe80::/10) internet yolunu degistirmez.
fn is_local_only(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.segments()[0] & 0xffc0 == 0xfe80,
    }
}

unsafe extern "system" fn on_change(_: *const c_void, row: *const MIB_UNICASTIPADDRESS_ROW, kind: MIB_NOTIFICATION_TYPE) {
    // Yalnizca ekleme/silme: omur yenileme gibi parametre bildirimleri gercek degisim degildir.
    if kind != MibAddInstance && kind != MibDeleteInstance {
        return;
    }
    let ip = row.as_ref().and_then(|r| match r.Address.si_family {
        AF_INET => Some(IpAddr::from(r.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes())),
        AF_INET6 => Some(IpAddr::from(r.Address.Ipv6.sin6_addr.u.Byte)),
        _ => None,
    });
    if !ip.is_some_and(is_local_only) {
        CHANGES.bump();
    }
}

/// Surec boyunca bir kez kaydolur. `false`: bildirim yok, saniyelik denetimle devam edilir.
pub fn start() -> bool {
    *REGISTERED.get_or_init(|| unsafe {
        let mut h = std::ptr::null_mut();
        NotifyUnicastIpAddressChange(AF_UNSPEC, Some(on_change), std::ptr::null(), 0, &mut h) == 0
    })
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum NetEvent {
    /// Baglanti kesildi.
    Down,
    /// Baglanti geldi, degisti veya bilgisayar uyandi: adresler ve DoH baglantilari tazelenmeli.
    Refresh,
}

/// Bildirimleri tek bir "tazele" kararina indirger (pesi sira gelen degisimler birlestirilir).
pub struct NetGate {
    up: bool,
    seen: u64,
    due: Option<Instant>,
    last: Instant,
    wall: SystemTime,
    changed: Option<Instant>,
}

/// Adresler bu sure sabit kalinca tazelenir (DHCP sirasinda birkac bildirim pes pese gelir).
pub const SETTLE: Duration = Duration::from_millis(400);
/// Saniyelik dongu bu kadar gecikirse bilgisayar uyumustur.
pub const SLEEP_GAP: Duration = Duration::from_secs(15);

impl NetGate {
    pub fn new(up: bool, generation: u64, now: Instant, wall: SystemTime) -> Self {
        NetGate { up, seen: generation, due: None, last: now, wall, changed: None }
    }

    /// `wall`: sistem saati. Monotonik saat uykuyu saymasa bile aradaki bosluk gorulur.
    pub fn step(&mut self, up: bool, generation: u64, now: Instant, wall: SystemTime) -> Option<NetEvent> {
        let slept = now.duration_since(self.last) > SLEEP_GAP || wall.duration_since(self.wall).is_ok_and(|d| d > SLEEP_GAP);
        (self.last, self.wall) = (now, wall);
        if generation != self.seen || slept || up && !self.up {
            self.seen = generation;
            self.due = Some(now + SETTLE);
        }
        if self.due.is_some() || !up {
            self.changed = Some(now);
        }
        let was = std::mem::replace(&mut self.up, up);
        if !up {
            return was.then_some(NetEvent::Down); // bekleyen tazeleme, ag gelince yapilir
        }
        if self.due.is_some_and(|d| d <= now) {
            self.due = None;
            return Some(NetEvent::Refresh);
        }
        None
    }

    /// Bir sonraki denetime kadar en cok ne kadar beklenebilir?
    pub fn wait(&self, now: Instant) -> Duration {
        // Ag yokken bekleyen tazeleme icin sik uyanilmaz; ag gelince bildirim zaten uyandirir.
        self.due.filter(|_| self.up).map_or(Duration::from_secs(1), |d| d.saturating_duration_since(now).clamp(Duration::from_millis(10), Duration::from_secs(1)))
    }
    /// Ag en az bu kadar suredir (ms) acik ve degismeden duruyor mu?
    pub fn stable_for(&self, ms: u64) -> bool {
        self.changed.is_none_or(|t| self.last.duration_since(t) >= Duration::from_millis(ms))
    }
    pub fn seen(&self) -> u64 {
        self.seen
    }
}
