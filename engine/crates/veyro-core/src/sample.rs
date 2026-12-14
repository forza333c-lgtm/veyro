//! Test ve `--selftest` icin yapay paketler + saglama toplami hesaplama.

use crate::packet::{be16, put16};

pub fn client_hello(sni: Option<&str>, padding: usize) -> Vec<u8> {
    let mut ext = Vec::new();
    if let Some(n) = sni {
        let n = n.as_bytes();
        ext.extend_from_slice(&[0, 0]);
        ext.extend_from_slice(&((n.len() + 5) as u16).to_be_bytes());
        ext.extend_from_slice(&((n.len() + 3) as u16).to_be_bytes());
        ext.push(0);
        ext.extend_from_slice(&(n.len() as u16).to_be_bytes());
        ext.extend_from_slice(n);
    }
    if padding > 0 {
        ext.extend_from_slice(&[0x00, 0x15]);
        ext.extend_from_slice(&(padding as u16).to_be_bytes());
        ext.extend(std::iter::repeat(0u8).take(padding));
    }
    let mut body = vec![0x03, 0x03];
    body.extend(0u8..32); // random
    body.push(32);
    body.extend(std::iter::repeat(0xABu8).take(32)); // session id
    body.extend_from_slice(&[0x00, 0x04, 0x13, 0x01, 0x13, 0x02]); // cipher suites
    body.extend_from_slice(&[0x01, 0x00]); // compression
    body.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    body.extend_from_slice(&ext);

    let mut hs = vec![0x01, (body.len() >> 16) as u8, (body.len() >> 8) as u8, body.len() as u8];
    hs.extend_from_slice(&body);
    let mut rec = vec![0x16, 0x03, 0x01];
    rec.extend_from_slice(&(hs.len() as u16).to_be_bytes());
    rec.extend_from_slice(&hs);
    rec
}

/// Yontem sinamasi icin ClientHello. `large`: tek segmente sigmaz ve SNI sonda kalir (guncel Discord gibi).
pub fn probe_hello(sni: &str, large: bool) -> Vec<u8> {
    if !large {
        return client_hello(Some(sni), 0);
    }
    const PAD: usize = 1500;
    let small = client_hello(Some(sni), 0);
    let ext = 5 + 4 + 2 + 32 + 1 + 32 + 6 + 2 + 2; // kayit, el sikisma, surum, random, oturum, sifreler, sikistirma, uzanti uzunlugu
    let mut b = small[..ext].to_vec();
    b.extend_from_slice(&[0x00, 0x15]);
    b.extend_from_slice(&(PAD as u16).to_be_bytes());
    b.resize(b.len() + PAD, 0);
    b.extend_from_slice(&small[ext..]);
    let added = PAD + 4;
    for (at, v) in [(3, be16(&small, 3) as usize), (7, be16(&small, 7) as usize), (ext - 2, be16(&small, ext - 2) as usize)] {
        put16(&mut b, at, (v + added) as u16);
    }
    b
}

fn write_tcp(b: &mut [u8], src_port: u16, dst_port: u16, seq: u32) {
    put16(b, 0, src_port);
    put16(b, 2, dst_port);
    b[4..8].copy_from_slice(&seq.to_be_bytes());
    b[12] = 0x50;
    b[13] = 0x18; // PSH|ACK
    put16(b, 14, 0xFFFF);
}

pub fn ipv4_tcp(payload: &[u8], seq: u32, ip_id: u16, src_port: u16, dst_port: u16) -> Vec<u8> {
    ipv4_tcp_to(payload, seq, ip_id, src_port, dst_port, [192, 168, 1, 10], [162, 159, 138, 232])
}

pub fn ipv4_tcp_to(payload: &[u8], seq: u32, ip_id: u16, src_port: u16, dst_port: u16, src: [u8; 4], dst: [u8; 4]) -> Vec<u8> {
    let mut b = vec![0u8; 40 + payload.len()];
    b[0] = 0x45;
    let l = b.len() as u16;
    put16(&mut b, 2, l);
    put16(&mut b, 4, ip_id);
    b[6] = 0x40;
    b[8] = 128;
    b[9] = 6;
    b[12..16].copy_from_slice(&src);
    b[16..20].copy_from_slice(&dst);
    write_tcp(&mut b[20..], src_port, dst_port, seq);
    b[40..].copy_from_slice(payload);
    fill_checksums(&mut b);
    b
}

pub fn ipv6_tcp(payload: &[u8], seq: u32, src_port: u16, dst_port: u16) -> Vec<u8> {
    let mut b = vec![0u8; 60 + payload.len()];
    b[0] = 0x60;
    put16(&mut b, 4, (20 + payload.len()) as u16);
    b[6] = 6;
    b[7] = 64;
    b[8] = 0xfd;
    b[23] = 0x10;
    b[24] = 0x26;
    b[25] = 0x06;
    b[39] = 0x01;
    write_tcp(&mut b[40..], src_port, dst_port, seq);
    b[60..].copy_from_slice(payload);
    fill_checksums(&mut b);
    b
}

pub fn dns_query(name: &str, qtype: u16, id: u16) -> Vec<u8> {
    let mut m = vec![0u8; 12];
    put16(&mut m, 0, id);
    put16(&mut m, 2, 0x0100); // RD
    put16(&mut m, 4, 1);
    for label in name.split('.') {
        m.push(label.len() as u8);
        m.extend_from_slice(label.as_bytes());
    }
    m.push(0);
    m.extend_from_slice(&qtype.to_be_bytes());
    m.extend_from_slice(&1u16.to_be_bytes());
    m
}

pub fn ipv4_udp_dns_query(name: &str, qtype: u16, id: u16, src_port: u16) -> Vec<u8> {
    let dns = dns_query(name, qtype, id);
    let mut b = vec![0u8; 28 + dns.len()];
    b[0] = 0x45;
    let l = b.len() as u16;
    put16(&mut b, 2, l);
    b[8] = 128;
    b[9] = 17;
    b[12..16].copy_from_slice(&[192, 168, 1, 10]);
    b[16..20].copy_from_slice(&[192, 168, 1, 1]);
    put16(&mut b, 20, src_port);
    put16(&mut b, 22, 53);
    put16(&mut b, 24, (8 + dns.len()) as u16);
    b[28..].copy_from_slice(&dns);
    fill_checksums(&mut b);
    b
}

fn sum16(data: &[u8], mut acc: u32) -> u32 {
    let mut i = 0;
    while i + 1 < data.len() {
        acc += be16(data, i) as u32;
        i += 2;
    }
    if i < data.len() {
        acc += (data[i] as u32) << 8;
    }
    acc
}

fn fold(mut acc: u32) -> u16 {
    while acc >> 16 != 0 {
        acc = (acc & 0xFFFF) + (acc >> 16);
    }
    !(acc as u16)
}

/// IPv4 / TCP / UDP saglama toplamlarini doldurur (yalnizca testler ve self-test icin; motorlar WinDivert'i kullanir).
pub fn fill_checksums(b: &mut [u8]) {
    let Some(p) = crate::packet::parse(b) else { return };
    let t = p.transport_offset;
    let tlen = p.total_len - t;
    let mut acc = 0u32;
    if p.version == 4 {
        put16(b, 10, 0);
        let c = fold(sum16(&b[..p.ip_header_len], 0));
        put16(b, 10, c);
        acc = sum16(&b[12..20], acc);
    } else {
        acc = sum16(&b[8..40], acc);
    }
    acc += p.protocol as u32 + tlen as u32;
    let ck = if p.is_tcp() { t + 16 } else { t + 6 };
    put16(b, ck, 0);
    let c = fold(sum16(&b[t..p.total_len], acc));
    put16(b, ck, if p.is_udp() && c == 0 { 0xFFFF } else { c });
}
