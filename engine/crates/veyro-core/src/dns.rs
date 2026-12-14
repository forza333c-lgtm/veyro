//! DNS sorgu ayristirma ve bellek-ici yanit olusturma.

use crate::packet::{be16, put16, PacketInfo};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU16, Ordering};

pub const TYPE_A: u16 = 1;
pub const TYPE_AAAA: u16 = 28;
pub const TYPE_HTTPS: u16 = 65;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub id: u16,
    pub flags: u16,
    /// Kucuk harfli ad, sonda nokta yok.
    pub name: String,
    pub qtype: u16,
    pub class: u16,
    /// Tek sorunun hemen sonrasindaki ofset.
    pub question_end: usize,
}

/// Yalnizca tek soruluk duz standart sorgulari kabul eder.
pub fn parse_query(m: &[u8]) -> Option<Query> {
    if m.len() < 17 {
        return None;
    }
    let flags = be16(m, 2);
    if flags & 0x8000 != 0 || (flags >> 11) & 0xF != 0 {
        return None;
    }
    if be16(m, 4) != 1 || be16(m, 6) != 0 {
        return None;
    }
    let mut name = String::with_capacity(48);
    let mut o = 12;
    loop {
        let l = *m.get(o)? as usize;
        if l == 0 {
            o += 1;
            break;
        }
        if l > 63 || o + 1 + l > m.len() || name.len() + l + 1 > 255 {
            return None; // sorgularda sikistirma yok
        }
        if !name.is_empty() {
            name.push('.');
        }
        for &c in &m[o + 1..o + 1 + l] {
            name.push(c.to_ascii_lowercase() as char);
        }
        o += 1 + l;
    }
    if o + 4 > m.len() || name.is_empty() {
        return None;
    }
    Some(Query { id: be16(m, 0), flags, name, qtype: be16(m, o), class: be16(m, o + 2), question_end: o + 4 })
}

/// Soruyu tekrarlayan NOERROR yaniti. A sorgulari icin verilen IPv4'leri tasir, digerleri bos yanittir.
pub fn build_response(query: &[u8], q: &Query, ips: &[Ipv4Addr], ttl: u32, dst: &mut [u8]) -> usize {
    let n_ans = if q.qtype == TYPE_A && q.class == 1 { ips.len().min(8) } else { 0 };
    let q_len = q.question_end - 12;
    let len = 12 + q_len + n_ans * 16;
    if dst.len() < len || query.len() < q.question_end {
        return 0;
    }
    put16(dst, 0, q.id);
    put16(dst, 2, 0x8000 | (q.flags & 0x0100) | 0x0080); // QR, RD kopyasi, RA, RCODE 0
    put16(dst, 4, 1);
    put16(dst, 6, n_ans as u16);
    put16(dst, 8, 0);
    put16(dst, 10, 0);
    dst[12..12 + q_len].copy_from_slice(&query[12..q.question_end]);
    let mut o = 12 + q_len;
    for ip in &ips[..n_ans] {
        dst[o] = 0xC0;
        dst[o + 1] = 0x0C;
        put16(dst, o + 2, TYPE_A);
        put16(dst, o + 4, 1);
        dst[o + 6..o + 10].copy_from_slice(&ttl.to_be_bytes());
        put16(dst, o + 10, 4);
        dst[o + 12..o + 16].copy_from_slice(&ip.octets());
        o += 16;
    }
    o
}

static IP_ID: AtomicU16 = AtomicU16::new(0x4A1D);

/// `payload`'i, `query`ye DNS sunucusunun cevabi gibi gorunen bir IP/UDP paketine sarar
/// (adresler ve portlar yer degistirir). Saglama toplamlari sifir birakilir.
pub fn build_udp_response(query: &[u8], qi: &PacketInfo, payload: &[u8], dst: &mut [u8]) -> usize {
    let ip_len = if qi.version == 4 { 20 } else { 40 };
    let total = ip_len + 8 + payload.len();
    if dst.len() < total || total > 65535 {
        return 0;
    }
    dst[..ip_len + 8].fill(0);
    if qi.version == 4 {
        dst[0] = 0x45;
        put16(dst, 2, total as u16);
        put16(dst, 4, IP_ID.fetch_add(1, Ordering::Relaxed));
        dst[8] = 64;
        dst[9] = 17;
        dst[12..16].copy_from_slice(&query[16..20]);
        dst[16..20].copy_from_slice(&query[12..16]);
    } else {
        dst[0] = 0x60;
        put16(dst, 4, (8 + payload.len()) as u16);
        dst[6] = 17;
        dst[7] = 64;
        dst[8..24].copy_from_slice(&query[24..40]);
        dst[24..40].copy_from_slice(&query[8..24]);
    }
    let u = ip_len;
    put16(dst, u, qi.dst_port);
    put16(dst, u + 2, qi.src_port);
    put16(dst, u + 4, (8 + payload.len()) as u16);
    dst[u + 8..total].copy_from_slice(payload);
    total
}
