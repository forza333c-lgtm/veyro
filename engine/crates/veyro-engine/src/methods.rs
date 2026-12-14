//! "Bağlantı yöntemi": kullaniciya gosterilen adlar ve secimin ozeti. Pencere metinleri buradan alir.

use crate::tuner::{MethodStatus, TEST_PROBES};

/// Kimlik, ad, aciklama. Mudahalesiz kontrol yontemi (S11) listede yoktur.
pub const METHODS: [(u8, &str, &str); 11] = [
    (9, "Yöntem 1", "Yakın sahte paket + bölme. Varsayılan."),
    (10, "Yöntem 2", "Daha uzağa giden sahte paket + bölme."),
    (2, "Yöntem 3", "Bozuk sahte paket + bölme."),
    (8, "Yöntem 4", "Parçalar arasında kısa bekleme."),
    (6, "Yöntem 5", "Tek baytlık bölme."),
    (5, "Yöntem 6", "Düz sırayla bölme."),
    (0, "Yöntem 7", "Yalnızca bölme, sahte paket yok."),
    (7, "Yöntem 8", "Üç parçaya bölme."),
    (4, "Yöntem 9", "Eski sıra numaralı sahte paket + ad bölme."),
    (3, "Yöntem 10", "Bozuk sahte paket + ad bölme."),
    (1, "Yöntem 11", "Site adının ortasından bölme."),
];

pub fn title(id: u8) -> &'static str {
    METHODS.iter().find(|m| m.0 == id).map_or("Müdahalesiz", |m| m.1)
}

/// Ayarlar satirinin aciklamasi. `manual`: elle secilen; `current`: motor acikken kullanilan.
pub fn summary(manual: Option<u8>, current: Option<u8>) -> String {
    match (manual, current) {
        (Some(id), _) => format!("Elle seçildi: {}", title(id)),
        (None, Some(id)) => format!("Otomatik · şu an {}", title(id)),
        (None, None) => "Otomatik (önerilir)".into(),
    }
}

/// Elle secilen yontem: motor acikken onun durumu (komut satiri secimi dahil), kapaliyken kayitli ayar.
pub fn manual(st: Option<&MethodStatus>, saved: Option<u8>) -> Option<u8> {
    match st {
        Some(m) => (!m.auto).then_some(m.current),
        None => saved,
    }
}

/// Satirin sagindaki yazi: son sinamanin sonucu, yoksa "kullanılıyor". Donen sayi renk: 0 vurgu, 1 iyi, 2 uyari, 3 kotu.
pub fn note(id: u8, st: &MethodStatus, active: bool) -> Option<(String, u8)> {
    match st.report[id as usize] {
        Some(TEST_PROBES) => Some(("Çalışıyor".into(), 1)),
        Some(0) => Some(("Çalışmıyor".into(), 3)),
        Some(n) => Some((format!("Kararsız {n}/{TEST_PROBES}"), 2)),
        None => (active && st.current == id).then(|| ("kullanılıyor".into(), 0)),
    }
}
