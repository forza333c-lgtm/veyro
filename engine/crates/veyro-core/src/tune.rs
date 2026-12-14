//! Otomatik yontem secimi: saf karar mantigi (ag ve Windows yok). Once KULLANILAN yontem sinanir; calisiyorsa hicbir sey
//! degismez. Calismiyorsa adaylar sirayla denenir ve yalnizca istikrarli gecen bir yontem secilir.

use crate::split::{DEFAULT_STRATEGY, STRATEGIES};

/// Her yontemin GERCEK Discord baglantilarindaki karnesi. Sinamayi gecip gercek kullanimda kotu calisan bir yontemde
/// kalinmaz; daha once daha iyi calismis olana donulur.
#[derive(Default)]
pub struct Memory {
    live: [(f32, f32); STRATEGIES.len()],
    /// Sinamayi gectigi halde gercek baglantilari kesilen yontemler (ag degisince temizlenir).
    distrusted: Vec<u8>,
    /// Ust uste "sinama geciyor ama gercek baglantilar kesiliyor" sayisi.
    contradictions: u32,
}

/// Celiski bu kadar tekrarlanirsa yontem birakilir.
const MAX_CONTRADICTIONS: u32 = 2;

impl Memory {
    /// Gercek baglanti sonuclari. Eski sonuclarin agirligi azalir (yaklasik son 50 baglanti).
    pub fn live(&mut self, id: u8, ok: u64, failed: u64) {
        let Some(s) = self.live.get_mut(id as usize) else { return };
        let keep = 0.98f32.powi((ok + failed).min(1000) as i32);
        *s = (s.0 * keep + ok as f32, s.1 * keep + failed as f32);
        if ok > 0 && failed == 0 {
            self.contradictions = 0;
        }
    }

    /// Gercek basari orani; yeterli veri yoksa `None`.
    pub fn rate(&self, id: u8) -> Option<f32> {
        let (ok, bad) = *self.live.get(id as usize)?;
        (ok + bad >= 5.0).then(|| ok / (ok + bad))
    }

    /// Ag degisti: baska bir hatta eski yargilar gecersizdir.
    pub fn forget_network(&mut self) {
        *self = Memory::default();
    }

    /// Gercek baglantilar kesilirken sinama yine gecti. `true`: bu yontem artik birakilmali.
    pub fn contradiction(&mut self, id: u8) -> bool {
        self.contradictions += 1;
        if self.contradictions < MAX_CONTRADICTIONS {
            return false;
        }
        self.contradictions = 0;
        if !self.distrusted.contains(&id) {
            self.distrusted.push(id);
        }
        true
    }

    /// Adaylar: guvenilmeyenler haric; gercekte iyi calistigi bilinenler once, kotu bilinenler (< %50) hic.
    pub fn candidates(&self, current: u8, good: &[u8]) -> Vec<u8> {
        let mut v = candidates(current, good);
        v.retain(|id| !self.distrusted.contains(id) && self.rate(*id).is_none_or(|r| r >= 0.5));
        v.sort_by_key(|id| !self.rate(*id).is_some_and(|r| r >= 0.9)); // kararli siralama
        v
    }

    /// Yeni aday kalmadi: gercek kullanimda en iyi olan. Mevcuttan belirgin iyi degilse mevcut kalir (gidip gelme olmaz).
    pub fn best(&self, current: u8) -> u8 {
        let now = self.rate(current).unwrap_or(0.0);
        (0..STRATEGIES.len() as u8)
            .filter_map(|id| self.rate(id).map(|r| (id, r)))
            .filter(|(id, r)| *id != current && *r > now + 0.1)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(current, |(id, _)| id)
    }

    /// Aday arama basarisiz bitti: ileride yeniden denenebilsin. Eski karneler yarilanir; hic kullanilmayan bir yontemin
    /// eski kotu notu zamanla gecersizlesir.
    pub fn forgive(&mut self) {
        self.distrusted.clear();
        self.live.iter_mut().for_each(|s| *s = (s.0 * 0.5, s.1 * 0.5));
    }
}

/// Tek bir sinama baglantisinin sonucu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Sunucu TLS duzeyinde yanitladi: engel asildi.
    Pass,
    /// TCP kuruldu ama ClientHello kesildi veya yanitsiz kaldi.
    Blocked,
    /// TCP baglantisi hic kurulamadi: ag sorunu, yontem hakkinda bilgi vermez.
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Kullanilan yontem calisiyor.
    Keep,
    /// Yeni yontem (id).
    Switch(u8),
    /// Hicbir aday istikrarli gecmedi; mevcut yontem korunur.
    NoneWorks,
    /// Ag yok/kararsiz: karar verilmedi.
    Offline,
    /// Cagiran vazgecti (kapanis).
    Cancelled,
}

// Esikler, "bazen calisan" yontemlerin sik oldugu varsayimiyla secildi: az sinama onlari iyi gosterir.

/// Kullanilan yontemin sorunsuz sayilmasi icin ust uste gecmesi gereken sinama (%60'lik bir yontem %13 ihtimalle gecer;
/// gecerse gercek baglanti hatalari yakalar).
pub const VERIFY: u32 = 4;
/// Ilk kesilmeden sonra istenen toplam gecis (en cok bir kesilme ile).
const RECHECK: u32 = 8;
/// Secilen yontemin gecmesi gereken sinama sayisi (tamami). %60'lik bir yontem %2'den az ihtimalle gecer.
pub const CONFIRM: u32 = 8;
/// Adaylarin genel sirasi: beklenen basari sirasi, en sonda mudahalesiz (S11). Baska hatlarda sira farkli olabilir; calisan
/// yontem hatirlandigi icin arama yalnizca bir kez yapilir.
const ORDER: [u8; 12] = [DEFAULT_STRATEGY, 10, 2, 8, 6, 5, 0, 7, 4, 3, 1, 11];

/// Denenecek adaylar: daha once bu bilgisayarda calismis olanlar one gecer. Her yontem bir kez, `current` haric.
pub fn candidates(current: u8, good: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = Vec::with_capacity(ORDER.len());
    for &id in good.iter().chain(&ORDER) {
        if id != current && (id as usize) < STRATEGIES.len() && !v.contains(&id) {
            v.push(id);
        }
    }
    v
}

/// `id`'yi basa alir; en cok 4 yontem hatirlanir.
pub fn remember(good: &mut Vec<u8>, id: u8) {
    good.retain(|g| *g != id);
    good.insert(0, id);
    good.truncate(4);
}

#[derive(Default)]
struct Score {
    pass: u32,
    blocked: u32,
    /// Ust uste (her seferinde baska adrese) baglanamama: ag sorunu isareti.
    offline: u32,
}

/// `n` gecis toplanana veya `max_blocked` asilana kadar sinar. `None`: vazgecildi.
fn run(s: &mut Score, id: u8, n: u32, max_blocked: u32, probe: &mut dyn FnMut(u8) -> Option<Probe>) -> Option<()> {
    while s.pass < n && s.blocked <= max_blocked && s.offline < 3 {
        match probe(id)? {
            Probe::Pass => (s.pass, s.offline) = (s.pass + 1, 0),
            Probe::Blocked => (s.blocked, s.offline) = (s.blocked + 1, 0),
            Probe::Offline => s.offline += 1,
        }
    }
    Some(())
}

/// `probe(id)` verilen yontemle tek bir baglanti sinar; `None` dondurmesi islemi iptal eder.
pub fn tune(current: u8, candidates: &[u8], mut probe: impl FnMut(u8) -> Option<Probe>) -> Verdict {
    decide(current, candidates, &mut probe).unwrap_or(Verdict::Cancelled)
}

fn decide(current: u8, candidates: &[u8], probe: &mut dyn FnMut(u8) -> Option<Probe>) -> Option<Verdict> {
    // Saglikli durumda yalnizca VERIFY kisa baglanti. Tek bir kesilme (kotu Wi-Fi) yontem degistirmez.
    let mut s = Score::default();
    run(&mut s, current, VERIFY, 0, probe)?;
    if s.offline >= 3 {
        return Some(Verdict::Offline);
    }
    if s.blocked == 0 {
        return Some(Verdict::Keep);
    }
    run(&mut s, current, RECHECK, 1, probe)?;
    if s.offline >= 3 {
        return Some(Verdict::Offline);
    }
    if s.blocked <= 1 {
        return Some(Verdict::Keep);
    }
    search(candidates, probe)
}

/// Yalnizca adaylari dener (mevcut yontem gercek kullanimda basarisiz oldugu icin birakiliyorsa).
pub fn search(candidates: &[u8], probe: &mut dyn FnMut(u8) -> Option<Probe>) -> Option<Verdict> {
    for &id in candidates {
        let mut s = Score::default();
        run(&mut s, id, CONFIRM, 0, probe)?;
        if s.offline >= 3 {
            return Some(Verdict::Offline);
        }
        if s.blocked == 0 {
            return Some(Verdict::Switch(id));
        }
    }
    Some(Verdict::NoneWorks)
}

/// Hicbir yontem calismadiginda yeniden deneme araligi (sn): kullaniciyi ve agi yormayacak sekilde artar.
pub fn retry_after_secs(failures: u32) -> u64 {
    [60, 300, 900, 3600][(failures.max(1) as usize - 1).min(3)]
}
