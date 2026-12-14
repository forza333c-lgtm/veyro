//! Discord adlarini DNS-over-HTTPS ile cozer (ISS duz DNS'i zehirliyor). Uc noktalar IP adresidir.
//! Onbellek + eszamanli ayni ad sorgularini birlestirme + kademeli (hedged) yaris.
//!
//! SES GECIKMESI DUZELTMELERI (orijinale gore):
//!  1. Ses sunucusu adlarina (`*.discord.media`) asla Cloudflare yedek IP'si verilmez ve basarisiz sonuc
//!     onbellege yazilmaz: yanlis IP, Discord'un sesli odaya saniyelerce baglanamamasinin nedeniydi.
//!  2. Ag hazir degilken (Windows acilisi / otomatik baslatma) yapilan basarisiz denemelerin yedek kayitlari,
//!     ag gelince silinir ve on-cozumleme + baglanti isitma yeniden yapilir.
//!  3. Bilinmeyen adlarda uc noktalar arasi bekleme 400 ms yerine 150 ms (ilk cevap kazanir).
//!  4. DoH baglantilari canli tutulur (Discord etkinken), boylece yeni ses sunucusu sorgusu TLS kurulumu beklemez.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use crate::sync::{LockExt, Pool, Pulse, Renewable};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use veyro_core::discord::{self, DiscordIps};
use veyro_core::doh_json;

const ENDPOINTS: [&str; 3] = ["https://1.1.1.1/dns-query?type=A&name=", "https://8.8.8.8/resolve?type=A&name=", "https://1.0.0.1/dns-query?type=A&name="];
const REQUEST_TIMEOUT: Duration = Duration::from_millis(2500);
/// Ayni anda en cok bu kadar ad cozulur / istek yapilir; arka plan isleri bunun yarisini gecemez.
const MAX_RESOLVES: usize = 6;
const MAX_REQUESTS: usize = 12;
const MAX_QUEUED: usize = 256;
const MAX_CACHE: usize = 512;
const MAX_CACHE_FILE: u64 = 512 * 1024;
const WARM_EVERY_MS: u64 = 45_000;
pub const HEDGE_INTERACTIVE: Duration = Duration::from_millis(150);
pub const HEDGE_BACKGROUND: Duration = Duration::from_millis(400);

#[derive(Clone)]
struct Entry {
    ips: Vec<Ipv4Addr>,
    expires: Instant,
    fallback: bool,
}

pub struct Pending {
    result: Mutex<Option<Vec<Ipv4Addr>>>,
    cv: Condvar,
    /// Kullanici (Discord) su an bu cevabi bekliyor; arka planda baslamis olsa da istekler one alinir.
    urgent: AtomicBool,
}

impl Pending {
    /// Sonuc (varsa), beklemeden.
    pub fn get(&self) -> Option<Vec<Ipv4Addr>> {
        self.result.locked().clone()
    }
    /// En fazla `timeout` bekler. `None`: henuz cevap yok.
    pub fn wait(&self, timeout: Duration) -> Option<Vec<Ipv4Addr>> {
        let g = self.result.locked();
        let (g, _) = self.cv.wait_timeout_while(g, timeout, |r| r.is_none()).unwrap_or_else(|e| e.into_inner());
        g.clone()
    }
}

/// Tek bir DoH istegi (URL -> cevap veya hata metni). Testler agsiz bir islev verir.
type Fetch = Box<dyn Fn(&str) -> Result<doh_json::DohAnswer, String> + Send + Sync>;

pub struct Resolver {
    fetch: Fetch,
    /// Acik DoH baglantilarini birakir: sonraki istek yeni baglanti kurar.
    renew: Box<dyn Fn() + Send + Sync>,
    /// Son isitmanin zamani (monotonik ms).
    warmed_ms: AtomicU64,
    cache: Mutex<HashMap<String, Entry>>,
    inflight: Mutex<HashMap<String, Arc<Pending>>>,
    pub ips: Arc<DiscordIps>,
    pub doh_answers: AtomicU64,
    pub fallback_answers: AtomicU64,
    pub last_error: Mutex<Option<String>>,
    /// Her tamamlanan cozumlemede artar (bekleyen DNS sorgulari uyanir).
    pub done: Pulse,
    resolves: Arc<Pool>,
    requests: Arc<Pool>,
}

/// Cozumleme nasil biterse bitsin (panik dahil) bekleyenler uyanir ve bekleyen kayit silinir.
struct Completion {
    owner: Arc<Resolver>,
    name: String,
    pending: Arc<Pending>,
    result: Vec<Ipv4Addr>,
}

impl Drop for Completion {
    fn drop(&mut self) {
        self.owner.inflight.locked().remove(&self.name);
        *self.pending.result.locked() = Some(std::mem::take(&mut self.result));
        self.pending.cv.notify_all();
        self.owner.done.bump();
    }
}

fn url_encode(name: &str) -> String {
    name.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_' { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

impl Resolver {
    pub fn new(ips: Arc<DiscordIps>) -> Arc<Self> {
        use ureq::tls::{TlsConfig, TlsProvider};
        let config = ureq::Agent::config_builder()
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
            .timeout_global(Some(REQUEST_TIMEOUT))
            .max_idle_age(Duration::from_secs(180))
            .max_idle_connections_per_host(4)
            .proxy(None)
            .user_agent("VEYRO")
            .build();
        // Hata veren istek baglantilarini birakir: olu bir baglanti havuzda kalip sonraki sorgulari da bekletmesin. Her uc
        // noktanin havuzu ayridir: engelli bir uc nokta, saglam olanin hazir baglantisini dusurmez.
        let agents: Arc<[Renewable<ureq::Agent>; ENDPOINTS.len()]> = Arc::new(std::array::from_fn(|_| {
            let config = config.clone();
            Renewable::new(move || config.new_agent())
        }));
        let all = agents.clone();
        Self::with_transport(
            ips,
            Box::new(move |url| {
                agents[ENDPOINTS.iter().position(|e| url.starts_with(e)).unwrap_or(0)].run(|agent| {
                    let mut resp = agent.get(url).header("accept", "application/dns-json").call().map_err(|e| e.to_string())?;
                    let body = resp.body_mut().with_config().limit(64 * 1024).read_to_string().map_err(|e| e.to_string())?;
                    doh_json::parse(&body).ok_or_else(|| "geçersiz DoH yanıtı".to_string())
                })
            }),
            Box::new(move || all.iter().for_each(Renewable::renew)),
        )
    }

    #[cfg(test)]
    pub fn with_fetch(ips: Arc<DiscordIps>, fetch: Fetch) -> Arc<Self> {
        Self::with_transport(ips, fetch, Box::new(|| ()))
    }

    pub fn with_transport(ips: Arc<DiscordIps>, fetch: Fetch, renew: Box<dyn Fn() + Send + Sync>) -> Arc<Self> {
        Arc::new(Resolver {
            fetch,
            renew,
            warmed_ms: AtomicU64::new(0),
            cache: Mutex::new(HashMap::new()),
            inflight: Mutex::new(HashMap::new()),
            ips,
            doh_answers: AtomicU64::new(0),
            fallback_answers: AtomicU64::new(0),
            last_error: Mutex::new(None),
            done: Pulse::default(),
            resolves: Pool::new("VX-DoH", MAX_RESOLVES, MAX_RESOLVES / 2, MAX_QUEUED, Duration::from_secs(20)),
            requests: Pool::new("VX-DoH-q", MAX_REQUESTS, MAX_REQUESTS / 2, MAX_QUEUED, Duration::from_secs(20)),
        })
    }

    /// Onbellekteki cevap (suresi dolmus olsa da). Dolmus/yedek ise arka planda yenileme baslatilir.
    pub fn cached(self: &Arc<Self>, name: &str) -> Option<Vec<Ipv4Addr>> {
        let e = self.cache.locked().get(name).cloned()?;
        if e.expires <= Instant::now() || e.fallback {
            self.resolve(name, HEDGE_BACKGROUND);
        }
        Some(e.ips)
    }

    /// Beklemeden verilebilecek en iyi cevap: son bilinen adresler, yoksa statik tablo (ses sunuculari icin yok).
    pub fn fallback(&self, name: &str) -> Option<Vec<Ipv4Addr>> {
        if let Some(e) = self.cache.locked().get(name) {
            if !e.ips.is_empty() {
                return Some(e.ips.clone());
            }
        }
        discord::static_fallback(name).map(|ip| vec![ip])
    }

    /// Ayni ad icin es zamanli cagrilar tek sorguyu paylasir. Havuz doluysa bos sonucla hemen biter.
    pub fn resolve(self: &Arc<Self>, name: &str, hedge: Duration) -> Arc<Pending> {
        let urgent = hedge <= HEDGE_INTERACTIVE;
        let p = {
            let mut inflight = self.inflight.locked();
            if let Some(p) = inflight.get(name) {
                let p = p.clone();
                drop(inflight);
                if urgent && !p.urgent.swap(true, SeqCst) {
                    self.resolves.promote(name);
                    self.requests.promote(name);
                }
                return p;
            }
            let p = Arc::new(Pending { result: Mutex::new(None), cv: Condvar::new(), urgent: AtomicBool::new(urgent) });
            inflight.insert(name.to_string(), p.clone());
            p
        };
        // Is calismadan dusurulurse de Completion'in Drop'u sonucu bildirir.
        let mut c = Completion { owner: self.clone(), name: name.to_string(), pending: p.clone(), result: Vec::new() };
        self.resolves.submit(name, urgent, move || c.result = c.owner.clone().resolve_core(&c.name, &c.pending.urgent));
        // Is kuyruga girmeden hemen once baska bir cagri acil istediyse onun one alma cagrisi bos kuyruk gormustur.
        if !urgent && p.urgent.load(SeqCst) {
            self.resolves.promote(name);
        }
        p
    }

    pub fn prefetch(self: &Arc<Self>, names: &[&str]) -> Vec<Arc<Pending>> {
        names.iter().map(|n| self.resolve(n, HEDGE_BACKGROUND)).collect()
    }

    /// Ag kesintisi sirasinda onbellege giren yedek kayitlari siler (ag geldikten sonra cagrilir).
    pub fn purge_fallbacks(&self) -> usize {
        let mut c = self.cache.locked();
        let before = c.len();
        c.retain(|_, e| !e.fallback);
        before - c.len()
    }

    /// Her uc noktaya hafif bir istek: TLS baglantisi havuzda hazir bekler.
    pub fn warm(self: &Arc<Self>) {
        self.warmed_ms.store(crate::clock::now_ms().max(1), Relaxed);
        for (i, ep) in ENDPOINTS.iter().enumerate().take(2) {
            let me = self.clone();
            let url = format!("{ep}discord.com");
            self.requests.submit(&format!("warm{i}"), false, move || drop(me.query(&url)));
        }
    }

    /// Son isitmadan beri WARM_EVERY_MS gectiyse baglantilari hazirlar. Her Discord sorgusunda cagrilir, ucuzdur.
    pub fn keep_warm(self: &Arc<Self>) {
        let (now, last) = (crate::clock::now_ms().max(1), self.warmed_ms.load(Relaxed));
        if now.saturating_sub(last) >= WARM_EVERY_MS || last == 0 {
            self.warm();
        }
    }

    /// Ag degisti veya uyanildi: eski baglantilar olu olabilir; zaman asimini beklemeden birakilir.
    pub fn reconnect(self: &Arc<Self>) {
        (self.renew)();
        self.warm();
    }

    /// Onbellege yazar; sinir asilirsa once en erken sona erecek kayit cikar.
    fn store(&self, name: &str, e: Entry) {
        let mut c = self.cache.locked();
        if c.len() >= MAX_CACHE && !c.contains_key(name) {
            if let Some(k) = c.iter().min_by_key(|(_, e)| e.expires).map(|(k, _)| k.clone()) {
                c.remove(&k);
            }
        }
        c.insert(name.into(), e);
    }

    fn query(&self, url: &str) -> Option<doh_json::DohAnswer> {
        match (self.fetch)(url) {
            Ok(a) => Some(a),
            Err(e) => {
                *self.last_error.locked() = Some(e);
                None
            }
        }
    }

    fn resolve_core(self: &Arc<Self>, name: &str, urgent: &AtomicBool) -> Vec<Ipv4Addr> {
        let (tx, rx) = mpsc::channel::<Option<doh_json::DohAnswer>>();
        let enc = url_encode(name);
        let mut started = 0;
        let mut finished = 0;
        let deadline = Instant::now() + REQUEST_TIMEOUT + Duration::from_millis(300);
        let start_next = |started: &mut usize| {
            let url = format!("{}{}", ENDPOINTS[*started], enc);
            let me = self.clone();
            let tx = tx.clone();
            let refused = tx.clone();
            let now_urgent = urgent.load(SeqCst);
            if !self.requests.submit(name, now_urgent, move || drop(tx.send(me.query(&url)))) {
                let _ = refused.send(None); // havuz dolu: gelmeyecek cevabi bekleme
            } else if !now_urgent && urgent.load(SeqCst) {
                self.requests.promote(name);
            }
            *started += 1;
        };
        start_next(&mut started);
        loop {
            let hedge = if urgent.load(SeqCst) { HEDGE_INTERACTIVE } else { HEDGE_BACKGROUND };
            let wait = if started < ENDPOINTS.len() { hedge } else { deadline.saturating_duration_since(Instant::now()) };
            match rx.recv_timeout(wait) {
                Ok(ans) => {
                    finished += 1;
                    if let Some(a) = ans {
                        if a.status == 3 {
                            self.store(name, Entry { ips: vec![], expires: Instant::now() + Duration::from_secs(60), fallback: false });
                            return vec![];
                        }
                        if a.status == 0 && !a.ips.is_empty() {
                            let ttl = doh_json::clamp_ttl(a.ttl, 60, 1800);
                            self.ips.add(&a.ips);
                            self.store(name, Entry { ips: a.ips.clone(), expires: Instant::now() + Duration::from_secs(ttl as u64), fallback: false });
                            self.doh_answers.fetch_add(1, Relaxed);
                            return a.ips;
                        }
                    }
                    if finished >= started && started < ENDPOINTS.len() {
                        start_next(&mut started); // hemen sonrakine gec
                    } else if finished >= ENDPOINTS.len() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started < ENDPOINTS.len() {
                        start_next(&mut started);
                    } else {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        // Tum uc noktalar basarisiz: daha eski bir DoH cevabi varsa onu tut.
        if let Some(old) = self.cache.locked().get(name) {
            if !old.fallback && !old.ips.is_empty() {
                return old.ips.clone();
            }
        }
        self.fallback_answers.fetch_add(1, Relaxed);
        match discord::static_fallback(name) {
            Some(ip) => {
                let fb = vec![ip];
                self.ips.add(&fb);
                self.store(name, Entry { ips: fb.clone(), expires: Instant::now() + Duration::from_secs(30), fallback: true });
                fb
            }
            None => Vec::new(), // ses sunucusu: yanlis adres vermek yerine hic onbelleklenmez
        }
    }

    /// Onceki oturumun adreslerini yukler (suresi dolmus olarak: hemen kullanilir, arka planda yenilenir).
    pub fn load_cache(&self, path: &Path) -> usize {
        if std::fs::metadata(path).map_or(true, |m| m.len() > MAX_CACHE_FILE) {
            return 0; // yok veya bozulmus/sismis: bellege alinmaz
        }
        let Ok(text) = std::fs::read_to_string(path) else { return 0 };
        let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(&text) else { return 0 };
        let mut n = 0;
        let mut c = self.cache.locked();
        for (k, v) in root {
            if c.len() >= MAX_CACHE {
                break;
            }
            if !discord::is_discord_str(&k) {
                continue;
            }
            let ips: Vec<Ipv4Addr> = v
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str()?.parse().ok()).filter(|ip| discord::is_public_v4(*ip)).take(8).collect())
                .unwrap_or_default();
            if ips.is_empty() {
                continue;
            }
            self.ips.add(&ips);
            c.insert(k.to_ascii_lowercase(), Entry { ips, expires: Instant::now(), fallback: false });
            n += 1;
        }
        n
    }

    pub fn save_cache(&self, path: &Path) {
        // Surec geneli: art arda acilan iki servis ayni gecici dosyayi kullanir.
        static SAVING: Mutex<()> = Mutex::new(());
        let _one = SAVING.locked();
        // Kilit yalnizca kopyalama suresince: yavas disk DNS cevaplarini bekletmesin.
        let mut keys: Vec<(String, Vec<Ipv4Addr>)> =
            self.cache.locked().iter().filter(|(_, e)| !e.fallback && !e.ips.is_empty()).map(|(k, e)| (k.clone(), e.ips.clone())).collect();
        keys.sort();
        let map: serde_json::Map<String, serde_json::Value> = keys
            .into_iter()
            .map(|(k, ips)| (k, serde_json::Value::Array(ips.iter().map(|ip| serde_json::Value::String(ip.to_string())).collect())))
            .collect();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Yarim dosya kalmasin: once gecici dosya, sonra ad degistirme.
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Servis durdu: isciler ve acik baglantilar hemen birakilir.
    pub fn close(&self) {
        self.resolves.close();
        self.requests.close();
        (self.renew)();
    }

    pub fn cache_len(&self) -> usize {
        self.cache.locked().len()
    }
}
