//! Discord trafigi ne sayilir; yedek adresler; ogrenilen Discord IP'leri; korunan el sikismalarin takibi.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::{Mutex, RwLock};

pub const SUFFIXES: &[&str] = &[
    "discord.com", "discord.gg", "discordapp.com", "discordapp.net", "discord.media", "discordcdn.com",
    "discord.co", "discord.dev", "discord.new", "discord.gift", "discord.gifts", "discord.design",
    "discord.store", "discord.tools", "discordstatus.com", "dis.gd", "discordactivities.com",
    "discordsays.com", "discordpartygames.com",
];

/// Baslangicta DoH ile cozulur: Discord'un ilk acilisi onbellekten cevaplanir.
pub const PREFETCH: &[&str] = &[
    "discord.com", "gateway.discord.gg", "cdn.discordapp.com", "media.discordapp.net", "discordapp.com",
    "updates.discord.com", "dl.discordapp.net", "discord.gg", "images-ext-1.discordapp.net",
    "images-ext-2.discordapp.net", "status.discord.com", "discordapp.net", "router.discordapp.net",
    "latency.discord.media", "remote-auth-gateway.discord.gg", "cdn.discord.com", "media.discord.com",
    "gateway-us-east1-b.discord.gg", "gateway-us-east1-c.discord.gg", "gateway-us-east1-d.discord.gg",
];

/// Tam eslesme veya gercek alt alan ("x.discord.com"); asla alt-dize eslesmesi degil. Bellek ayirmaz.
pub fn is_discord(host: &[u8]) -> bool {
    let h = match host.last() {
        Some(b'.') => &host[..host.len() - 1],
        _ => host,
    };
    SUFFIXES.iter().any(|s| {
        let s = s.as_bytes();
        if h.len() == s.len() {
            h.eq_ignore_ascii_case(s)
        } else {
            h.len() > s.len() && h[h.len() - s.len() - 1] == b'.' && h[h.len() - s.len()..].eq_ignore_ascii_case(s)
        }
    })
}

pub fn is_discord_str(host: &str) -> bool {
    is_discord(host.as_bytes())
}

/// Discord'un TLS kullandigi portlar. Ses sinyali sunuculari 443 disindakileri de kullanir.
pub const TLS_PORTS: [u16; 6] = [443, 2053, 2083, 2087, 2096, 8443];

/// Sesli sohbet sinyal sunuculari (`<ad>.discord.media`).
pub fn is_voice_host(host: &str) -> bool {
    let h = host.trim_end_matches('.');
    h.len() > ".discord.media".len()
        && h[h.len() - ".discord.media".len()..].eq_ignore_ascii_case(".discord.media")
        && !h.eq_ignore_ascii_case("latency.discord.media")
}

/// DoH'a hic ulasilamazsa son care: eski calisan surumun Cloudflare adresleri.
/// `c-...` ses sunuculari Cloudflare arkasindadir ve adi (SNI) her Cloudflare adresinde dogru sunucuya ulasir.
/// Baska bicimdeki ses sunuculari icin `None`: adresleri ancak gercek bir DNS cevabindan gelir.
pub fn static_fallback(host: &str) -> Option<Ipv4Addr> {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if is_voice_host(host) {
        return h.starts_with("c-").then_some(Ipv4Addr::new(162, 159, 137, 234));
    }
    let ip = if h.starts_with("updates.") || h.starts_with("updater.") {
        [162, 159, 137, 232]
    } else if h.ends_with("discord.gg") || h.ends_with("discord.media") || h.contains("gateway") || h.starts_with("router.") {
        [162, 159, 135, 234]
    } else if h.ends_with("discordapp.net")
        || h.ends_with("discordcdn.com")
        || ["cdn.", "media.", "images", "attachments.", "uploads."].iter().any(|p| h.starts_with(p))
    {
        [162, 159, 135, 233]
    } else {
        [162, 159, 138, 232]
    };
    Some(Ipv4Addr::from(ip))
}

/// Hicbir Discord sunucusunun sahip olamayacagi adresleri reddeder (ozel, loopback, multicast, ISS engel sayfasi).
pub fn is_public_v4(ip: Ipv4Addr) -> bool {
    let b = ip.octets();
    !(b[0] == 0
        || b[0] == 10
        || b[0] == 127
        || b[0] >= 224
        || (b[0] == 169 && b[1] == 254)
        || (b[0] == 172 && (16..=31).contains(&b[1]))
        || (b[0] == 192 && b[1] == 168)
        || (b[0] == 100 && (64..=127).contains(&b[1]))
        || b == [195, 175, 254, 2])
}

/// Discord'a ait IPv4'ler: Discord adlari icin verilen her adres + Cloudflare 162.159.0.0/16.
#[derive(Default)]
pub struct DiscordIps {
    learned: RwLock<HashSet<u32>>,
}

impl DiscordIps {
    pub fn contains(&self, ip: u32) -> bool {
        (ip >> 16) == ((162 << 8) | 159) || self.learned.read().map(|s| s.contains(&ip)).unwrap_or(false)
    }
    pub fn add(&self, ips: &[Ipv4Addr]) {
        if let Ok(mut s) = self.learned.write() {
            if s.len() > 4096 {
                s.clear();
            }
            s.extend(ips.iter().map(|i| u32::from(*i)));
        }
    }
    pub fn len(&self) -> usize {
        self.learned.read().map(|s| s.len()).unwrap_or(0)
    }
}

/// Her korunan baglantinin ClientHello'sunun ne zaman bolundugunu tutar (anahtar: sunucu IPv4 + sunucu portu + istemci portu).
/// Gelen ServerHello = "sunucu yanitladi", hemen gelen RST = "el sikismada kesildi", hicbiri = "yanitsiz".
#[derive(Default)]
pub struct SplitTracker {
    recent: Mutex<HashMap<u64, u64>>,
}

impl SplitTracker {
    #[inline]
    fn key((ip, port): (u32, u16), client_port: u16) -> u64 {
        ((ip as u64) << 32) | ((port as u64) << 16) | client_port as u64
    }
    pub fn mark(&self, server: (u32, u16), client_port: u16, at_ms: u64) {
        let mut m = self.recent.lock().unwrap();
        if m.len() > 8192 {
            m.clear();
        }
        m.insert(Self::key(server, client_port), at_ms);
    }
    /// Baglantiyi cikarir; izleniyorduysa ne zaman bolundugunu dondurur.
    pub fn resolve(&self, server: (u32, u16), client_port: u16) -> Option<u64> {
        let mut m = self.recent.lock().unwrap();
        if m.is_empty() {
            return None;
        }
        m.remove(&Self::key(server, client_port))
    }
    /// `older_than_ms`'den eski (yanit da RST de gelmemis) baglantilari cikarir ve sayar.
    pub fn sweep(&self, now_ms: u64, older_than_ms: u64) -> u64 {
        let mut m = self.recent.lock().unwrap();
        let before = m.len();
        m.retain(|_, &mut at| now_ms.saturating_sub(at) <= older_than_ms);
        (before - m.len()) as u64
    }
    /// Bekleyen baglantilar unutulur: yontem veya ag degisti, sonuclari yeni durumu anlatmaz.
    pub fn clear(&self) {
        self.recent.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    pub fn len(&self) -> usize {
        self.recent.lock().unwrap().len()
    }
}
