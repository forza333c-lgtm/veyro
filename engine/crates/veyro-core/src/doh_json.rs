//! Cloudflare (/dns-query) ve Google (/resolve) ortak JSON bicimi.

use crate::discord::is_public_v4;
use std::net::Ipv4Addr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DohAnswer {
    /// DNS durum kodu (0 = tamam, 3 = NXDOMAIN, ...).
    pub status: u32,
    pub ips: Vec<Ipv4Addr>,
    /// En kucuk A kaydi TTL'i (yoksa 300).
    pub ttl: u32,
}

/// Ayristirilamazsa `None`. Yalnizca kamuya acik IPv4 A kayitlari alinir (CNAME zinciri atlanir).
pub fn parse(json: &str) -> Option<DohAnswer> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let status = v.get("Status")?.as_u64()? as u32;
    let mut ips = Vec::new();
    let mut ttl = 300u32;
    if status == 0 {
        if let Some(list) = v.get("Answer").and_then(|a| a.as_array()) {
            for a in list {
                if a.get("type").and_then(|t| t.as_u64()) != Some(1) {
                    continue;
                }
                let Some(ip) = a.get("data").and_then(|d| d.as_str()).and_then(|s| s.parse::<Ipv4Addr>().ok()) else { continue };
                if !is_public_v4(ip) || ips.contains(&ip) || ips.len() >= 8 {
                    continue;
                }
                ips.push(ip);
                if let Some(t) = a.get("TTL").and_then(|t| t.as_u64()) {
                    ttl = ttl.min(t.min(u32::MAX as u64) as u32);
                }
            }
        }
    }
    Some(DohAnswer { status, ips, ttl })
}

pub fn clamp_ttl(ttl: u32, min: u32, max: u32) -> u32 {
    ttl.clamp(min, max)
}
