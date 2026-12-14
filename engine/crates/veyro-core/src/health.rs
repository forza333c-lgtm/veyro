//! Saglik degerlendirmesi (saf) ve bildirim kapisi. Orijinal Veyro kurallariyla ayni.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Iyi = 0,
    Uyari = 1,
    Kritik = 2,
}

impl Level {
    pub fn text(self) -> &'static str {
        match self {
            Level::Iyi => "İYİ",
            Level::Uyari => "UYARI",
            Level::Kritik => "KRİTİK",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaultKind {
    NetworkDown,
    DriverOpenFailed,
    EngineRestarting,
    EngineCoolingDown,
    PacketPathStuck,
    DohUnreachable,
    DnsSlow,
    IspReset,
    NoServerAnswer,
    MeasurementBlind,
    HighResource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub kind: FaultKind,
    pub level: Level,
    pub component: &'static str,
    pub message: String,
}

/// Degerlendirme penceresindeki sayaclar (toplam degil, fark).
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub network_up: bool,
    pub tls_running: bool,
    pub tls_cooling_down: bool,
    pub tls_open_failures: u32,
    pub tls_error: Option<String>,
    pub tls_busy_ms: u64,
    pub engine_restarts_delta: u32,
    pub outcome_sniffer_running: bool,
    pub dns_answers: u64,
    pub dns_slow: u64,
    pub doh_ok: u64,
    pub doh_fallbacks: u64,
    pub hs_answered: u64,
    pub hs_reset: u64,
    pub hs_unanswered: u64,
    pub private_mb: u64,
    pub private_mb_growth: u64,
}

pub const MIN_HANDSHAKES: u64 = 5;
pub const MIN_DNS_ANSWERS: u64 = 5;
pub const STUCK_MS: u64 = 3000;
pub const MIN_HANDSHAKES_FOR_WARNING: u64 = 10;
pub const MIN_FAILURES_FOR_WARNING: u64 = 3;

fn f(kind: FaultKind, level: Level, component: &'static str, message: String) -> Finding {
    Finding { kind, level, component, message }
}

pub fn evaluate(i: &Input) -> Vec<Finding> {
    let mut v = Vec::new();
    if !i.network_up {
        v.push(f(FaultKind::NetworkDown, Level::Uyari, "Ağ", "Ağ bağlantısı yok (VEYRO kaynaklı değil); bağlantı dönünce devam edilir.".into()));
        return v;
    }
    if i.tls_cooling_down {
        v.push(f(FaultKind::EngineCoolingDown, Level::Kritik, "WinDivert/TLS", "TLS motoru çok sık durdu; 60 sn bekleniyor (trafik korumasız akıyor).".into()));
    } else if !i.tls_running && i.tls_open_failures >= 3 {
        v.push(f(FaultKind::DriverOpenFailed, Level::Kritik, "WinDivert", format!("WinDivert açılamıyor: {}", i.tls_error.as_deref().unwrap_or("?"))));
    } else if !i.tls_running {
        v.push(f(FaultKind::EngineRestarting, Level::Uyari, "WinDivert/TLS", "TLS motoru yeniden başlatılıyor.".into()));
    } else if i.engine_restarts_delta > 0 {
        v.push(f(FaultKind::EngineRestarting, Level::Uyari, "WinDivert", format!("Motor {} kez yeniden başlatıldı (otomatik).", i.engine_restarts_delta)));
    }
    if i.tls_busy_ms >= STUCK_MS {
        v.push(f(FaultKind::PacketPathStuck, Level::Kritik, "Paket işleme", format!("Bir paket {} ms'dir işleniyor (takılma).", i.tls_busy_ms)));
    }
    if !i.outcome_sniffer_running {
        v.push(f(FaultKind::MeasurementBlind, Level::Uyari, "Ölçüm", "Sonuç ölçümü çalışmıyor: 'kesilen 0' değeri geçersiz.".into()));
    }
    if i.doh_ok == 0 && i.doh_fallbacks >= 3 {
        v.push(f(FaultKind::DohUnreachable, Level::Uyari, "DNS", "DNS-over-HTTPS'e ulaşılamıyor; yedek IP tablosu kullanılıyor.".into()));
    }
    if i.dns_answers >= MIN_DNS_ANSWERS && i.dns_slow * 100 >= i.dns_answers * 30 {
        v.push(f(FaultKind::DnsSlow, Level::Uyari, "DNS", format!("DNS yanıtlarının {}/{} kadarı yavaş (>300 ms).", i.dns_slow, i.dns_answers)));
    }
    let decided = i.hs_answered + i.hs_reset + i.hs_unanswered;
    let level = handshake_level(decided, i.hs_reset + i.hs_unanswered);
    if level != Level::Iyi {
        if i.hs_reset >= i.hs_unanswered {
            v.push(f(FaultKind::IspReset, level, "DPI stratejisi", format!("{}/{} korunan bağlantı el sıkışmada RST ile kesildi: ISS engeli aşılamıyor olabilir.", i.hs_reset, decided)));
        } else {
            v.push(f(FaultKind::NoServerAnswer, level, "Bağlantı", format!("{}/{} korunan bağlantıya sunucu yanıt vermedi (RST yok).", i.hs_unanswered, decided)));
        }
    }
    if i.private_mb >= 300 || i.private_mb_growth >= 150 {
        v.push(f(FaultKind::HighResource, Level::Uyari, "Kaynak", format!("Bellek: {} MB (başlangıca göre +{} MB).", i.private_mb, i.private_mb_growth)));
    }
    v
}

/// Kritik: en az 5 karar verilmis el sikismanin yarisi basarisiz. Uyari: >=10 karar, >=3 basarisiz ve %20+.
pub fn handshake_level(decided: u64, failed: u64) -> Level {
    if decided < MIN_HANDSHAKES {
        Level::Iyi
    } else if failed * 2 >= decided {
        Level::Kritik
    } else if decided >= MIN_HANDSHAKES_FOR_WARNING && failed >= MIN_FAILURES_FOR_WARNING && failed * 5 >= decided {
        Level::Uyari
    } else {
        Level::Iyi
    }
}

/// Son 5 dakikanin el sikisma sonuclari. Sorun duzelince (son sonuclarin `MIN_HANDSHAKES` kadari basarili) eski hatalar
/// sayilmaz: gecmis bir kesinti gostergeyi dakikalarca sari/kirmizi tutmaz.
#[derive(Default)]
pub struct HandshakeWindow {
    items: std::collections::VecDeque<(u64, [u64; 3])>,
}

impl HandshakeWindow {
    pub const SPAN_MS: u64 = 5 * 60_000;

    pub fn push(&mut self, now_ms: u64, answered: u64, reset: u64, unanswered: u64) {
        if answered + reset + unanswered > 0 {
            self.items.push_back((now_ms, [answered, reset, unanswered]));
        }
        while self.items.front().is_some_and(|(t, _)| now_ms.saturating_sub(*t) > Self::SPAN_MS) {
            self.items.pop_front();
        }
    }

    /// (yanitlanan, kesilen, yanitsiz)
    pub fn sum(&self) -> (u64, u64, u64) {
        let (mut s, mut clean) = ([0u64; 3], 0);
        for (_, v) in self.items.iter().rev() {
            if v[1] + v[2] == 0 && s[1] + s[2] == 0 {
                clean += v[0];
                if clean >= MIN_HANDSHAKES {
                    return (clean, 0, 0);
                }
            }
            (0..3).for_each(|i| s[i] += v[i]);
        }
        (s[0], s[1], s[2])
    }

    /// Yontem veya ag degisti: eski sonuclar yeni durumu anlatmaz.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

pub fn overall(f: &[Finding]) -> Level {
    f.iter().map(|x| x.level).max().unwrap_or(Level::Iyi)
}

pub fn handshakes_text(answered: u64, reset: u64, unanswered: u64, pending: u64) -> String {
    let decided = answered + reset + unanswered;
    if decided == 0 && pending == 0 {
        return "TEST EDİLMEDİ (Discord bağlantısı olmadı)".into();
    }
    let mut s = format!("{answered}/{decided} sunucu yanıtladı, RST {reset}, yanıtsız {unanswered}");
    if pending > 0 {
        s += &format!(", sonuç bekleyen {pending}");
    }
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertEvent {
    None,
    CriticalStarted,
    Notify,
    NotifySuppressed,
    RecoveredQuietly,
    RecoveredAfterAlert,
}

/// Kirmizi durumun gercek ve suren bir sorun olup olmadigina karar verir (60 sn tolerans, 10 dk bekleme).
pub struct AlertGate {
    critical_since: Option<u64>,
    ok_since: Option<u64>,
    last_notify_at: Option<u64>,
    threshold_passed: bool,
}

impl Default for AlertGate {
    fn default() -> Self {
        Self { critical_since: None, ok_since: None, last_notify_at: None, threshold_passed: false }
    }
}

impl AlertGate {
    pub const GRACE_MS: u64 = 60_000;
    pub const RECOVER_MS: u64 = 10_000;
    pub const COOLDOWN_MS: u64 = 10 * 60_000;

    pub fn update(&mut self, critical: bool, now: u64) -> AlertEvent {
        if critical {
            self.ok_since = None;
            let Some(since) = self.critical_since else {
                self.critical_since = Some(now);
                return AlertEvent::CriticalStarted;
            };
            if self.threshold_passed || now - since < Self::GRACE_MS {
                return AlertEvent::None;
            }
            self.threshold_passed = true;
            if matches!(self.last_notify_at, Some(t) if now - t < Self::COOLDOWN_MS) {
                return AlertEvent::NotifySuppressed;
            }
            self.last_notify_at = Some(now);
            return AlertEvent::Notify;
        }
        if self.critical_since.is_none() {
            return AlertEvent::None;
        }
        let ok = *self.ok_since.get_or_insert(now);
        if now - ok < Self::RECOVER_MS {
            return AlertEvent::None;
        }
        let passed = self.threshold_passed;
        self.critical_since = None;
        self.ok_since = None;
        self.threshold_passed = false;
        if passed { AlertEvent::RecoveredAfterAlert } else { AlertEvent::RecoveredQuietly }
    }
}
