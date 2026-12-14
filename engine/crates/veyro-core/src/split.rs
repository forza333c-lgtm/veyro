//! Kanitlanmis bolme donusumu (orijinal Veyro ile bire bir):
//! ClientHello segmenti `at` payload baytindan bolunur:
//!   onek   = basliklar + payload[0..at)   (orijinal seq, orijinal IP ID)
//!   kalan  = basliklar + payload[at..]    (seq + at, IPv4 ID + 1)
//! Saglama toplamlari gonderimden once WinDivert tarafindan doldurulur.

use crate::packet::{be16, be32, put16, put32, PacketInfo};

pub const FRAGMENT_SIZE: usize = 2;

/// `at` payload baytindan boler. Basari: (onek_uzunlugu, kalan_uzunlugu).
pub fn split_at(pkt: &[u8], p: &PacketInfo, at: usize, prefix: &mut [u8], remainder: &mut [u8]) -> Option<(usize, usize)> {
    if !p.is_tcp() || at == 0 || p.payload_len <= at {
        return None;
    }
    let hdr = p.payload_offset;
    let l1 = hdr + at;
    let l2 = p.total_len - at;
    if prefix.len() < l1 || remainder.len() < l2 {
        return None;
    }
    prefix[..l1].copy_from_slice(&pkt[..l1]);
    remainder[..hdr].copy_from_slice(&pkt[..hdr]);
    remainder[hdr..l2].copy_from_slice(&pkt[hdr + at..p.total_len]);

    if p.version == 6 {
        put16(prefix, 4, (l1 - 40) as u16);
        put16(remainder, 4, (l2 - 40) as u16);
    } else {
        put16(prefix, 2, l1 as u16);
        put16(remainder, 2, l2 as u16);
        let id = be16(remainder, 4);
        put16(remainder, 4, id.wrapping_add(1));
    }
    let seq = be32(pkt, p.tcp_seq_offset());
    put32(remainder, p.tcp_seq_offset(), seq.wrapping_add(at as u32));
    Some((l1, l2))
}

/// DPI icin yem: gercek ClientHello ile ayni IP/TCP basliklari, masum bir ana bilgisayar icin ClientHello.
pub fn build_fake(pkt: &[u8], p: &PacketInfo, fake_hello: &[u8], old_seq: bool, dst: &mut [u8]) -> usize {
    let hdr = p.payload_offset;
    let total = hdr + fake_hello.len();
    if !p.is_tcp() || dst.len() < total || total > 65535 {
        return 0;
    }
    dst[..hdr].copy_from_slice(&pkt[..hdr]);
    dst[hdr..total].copy_from_slice(fake_hello);
    if p.version == 6 {
        put16(dst, 4, (total - 40) as u16);
    } else {
        put16(dst, 2, total as u16);
    }
    if old_seq {
        let seq = be32(pkt, p.tcp_seq_offset());
        put32(dst, p.tcp_seq_offset(), seq.wrapping_sub(10_000));
    }
    total
}

pub fn corrupt_tcp_checksum(pkt: &mut [u8], p: &PacketInfo) {
    let ck = p.transport_offset + 16;
    let v = be16(pkt, ck);
    put16(pkt, ck, v ^ 0x5A5A);
}

/// IPv4 TTL / IPv6 hop limit yazar.
pub fn set_ttl(pkt: &mut [u8], p: &PacketInfo, ttl: u8) {
    if p.version == 4 {
        pkt[8] = ttl;
    } else {
        pkt[7] = ttl;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeMode {
    None,
    BadChecksum,
    OldSeq,
    LowTtl,
}

#[derive(Clone, Copy, Debug)]
pub struct Strategy {
    pub id: u8,
    pub name: &'static str,
    pub no_split: bool,
    pub first_at: usize,
    pub sni_split: bool,
    pub three_way: bool,
    pub reverse: bool,
    pub fake: FakeMode,
    pub fake_ttl: u8,
    pub delay_ms: u32,
}

const fn s(id: u8, name: &'static str, no_split: bool, first_at: usize, sni_split: bool, three_way: bool, reverse: bool, fake: FakeMode, fake_ttl: u8, delay_ms: u32) -> Strategy {
    Strategy { id, name, no_split, first_at, sni_split, three_way, reverse, fake, fake_ttl, delay_ms }
}

/// Baglanti yontemleri. Varsayilan: S9.
pub const STRATEGIES: [Strategy; 12] = [
    s(0, "S0 2-byte ters bolme (orijinal)", false, 2, false, false, true, FakeMode::None, 0, 0),
    s(1, "S1 SNI ortasindan ters bolme", false, 2, true, false, true, FakeMode::None, 0, 0),
    s(2, "S2 sahte(bozuk checksum) + S0", false, 2, false, false, true, FakeMode::BadChecksum, 0, 0),
    s(3, "S3 sahte(bozuk checksum) + S1", false, 2, true, false, true, FakeMode::BadChecksum, 0, 0),
    s(4, "S4 sahte(eski seq) + S1", false, 2, true, false, true, FakeMode::OldSeq, 0, 0),
    s(5, "S5 2-byte ileri sira", false, 2, false, false, false, FakeMode::None, 0, 0),
    s(6, "S6 1-byte ters bolme", false, 1, false, false, true, FakeMode::None, 0, 0),
    s(7, "S7 3 parca ters (1 + SNI ortasi)", false, 1, false, true, true, FakeMode::None, 0, 0),
    s(8, "S8 S0 + parcalar arasi 1 ms", false, 2, false, false, true, FakeMode::None, 0, 1),
    s(9, "S9 sahte(TTL 4) + S0", false, 2, false, false, true, FakeMode::LowTtl, 4, 0),
    s(10, "S10 sahte(TTL 8) + S0", false, 2, false, false, true, FakeMode::LowTtl, 8, 0),
    s(11, "S11 bolme yok (kontrol)", true, 2, false, false, true, FakeMode::None, 0, 0),
];

pub const DEFAULT_STRATEGY: u8 = 9;

pub fn strategy(id: u8) -> Option<&'static Strategy> {
    STRATEGIES.get(id as usize)
}
