//! TLS ClientHello incelemesi (yalnizca ilk segment).

use crate::packet::be16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelloKind {
    /// TLS ClientHello'nun ilk segmenti degil.
    NotHello,
    /// SNI'si ayristirilan ClientHello.
    Sni,
    /// SNI'siz (veya gecersiz SNI'li) tam ClientHello.
    NoSni,
    /// ClientHello sonraki segmentte devam ediyor ve SNI bu segmentte yok.
    Truncated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello<'a> {
    pub kind: HelloKind,
    /// Kucuk harfe cevrilmemis ham SNI baytlari (yalnizca `Sni` icin).
    pub sni: &'a [u8],
    /// SNI baytlarinin payload icindeki ofseti.
    pub sni_offset: usize,
}

impl<'a> Hello<'a> {
    const fn kind(kind: HelloKind) -> Self {
        Hello { kind, sni: &[], sni_offset: 0 }
    }
    /// SNI'yi kucuk harfli `String` olarak dondurur (yalnizca gunluk icin; sicak yolda kullanilmaz).
    pub fn sni_string(&self) -> Option<String> {
        if self.kind != HelloKind::Sni {
            return None;
        }
        Some(self.sni.iter().map(|c| c.to_ascii_lowercase() as char).collect())
    }
}

/// Tek bir TCP payload'ini inceler. Hicbir zaman sinir disini okumaz ve bellek ayirmaz.
pub fn inspect(p: &[u8]) -> Hello<'_> {
    if p.len() < 6 || p[0] != 0x16 || p[1] != 0x03 || p[5] != 0x01 {
        return Hello::kind(HelloKind::NotHello);
    }
    let record_end = 5 + be16(p, 3) as usize;
    let truncated = record_end > p.len();
    let end = record_end.min(p.len());
    let short = || Hello::kind(if truncated { HelloKind::Truncated } else { HelloKind::NoSni });

    let mut o = 9 + 2 + 32; // kayit(5) + hs(4) + surum(2) + random(32)
    if o + 1 > end {
        return short();
    }
    o += 1 + p[o] as usize; // session id
    if o + 2 > end {
        return short();
    }
    o += 2 + be16(p, o) as usize; // cipher suites
    if o + 1 > end {
        return short();
    }
    o += 1 + p[o] as usize; // compression
    if o + 2 > end {
        return short();
    }
    let ext_end = o + 2 + be16(p, o) as usize;
    o += 2;

    while o + 4 <= ext_end.min(end) {
        let ty = be16(p, o);
        let len = be16(p, o + 2) as usize;
        o += 4;
        if ty == 0 {
            if o + 5 > end || o + len > ext_end {
                return short();
            }
            if p[o + 2] != 0 {
                return Hello::kind(HelloKind::NoSni);
            }
            let name_len = be16(p, o + 3) as usize;
            if name_len == 0 || name_len > 253 || 5 + name_len > len {
                return Hello::kind(HelloKind::NoSni);
            }
            if o + 5 + name_len > end {
                return short();
            }
            let name = &p[o + 5..o + 5 + name_len];
            if !name.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-' || c == b'_') {
                return Hello::kind(HelloKind::NoSni);
            }
            return Hello { kind: HelloKind::Sni, sni: name, sni_offset: o + 5 };
        }
        o += len;
    }
    short()
}

/// Giden payload, istemcinin YALNIZCA sunucu ClientHello'ya yanit verdikten sonra gonderdigi bir TLS kaydi mi?
/// (ChangeCipherSpec 0x14, Handshake 0x16 (ClientHello disi), ApplicationData 0x17; surum 3.x)
pub fn is_post_hello_record(p: &[u8]) -> bool {
    p.len() >= 5
        && matches!(p[0], 0x14 | 0x16 | 0x17)
        && p[1] == 0x03
        && p[2] <= 0x04
        && (p[0] != 0x16 || p.len() < 6 || p[5] != 0x01)
}

/// Gelen payload bir ServerHello mu? (kayit 0x16, el sikisma tipi 0x02)
pub fn is_server_hello(p: &[u8]) -> bool {
    p.len() >= 6 && p[0] == 0x16 && p[1] == 0x03 && p[5] == 0x02
}
