//! Yalnizca olcum, SNIFF kipi (paketler kopyalanir, asla tutulmaz): korunan her el sikismanin sonucu.
//!  - Gelen ServerHello  => sunucu yanitladi (orijinalde giden trafikten dolayli olculuyordu)
//!  - 3 sn icinde RST    => el sikismada kesildi (genellikle ISS DPI'si)

use super::tls::ExtraPorts;
use super::{Handler, Io};
use crate::windivert::Address;
use std::sync::atomic::{AtomicU64, Ordering::*};
use std::sync::Arc;
use veyro_core::discord::SplitTracker;
use veyro_core::{packet, tls};

pub const FILTER_NARROW: &str = "inbound and (tcp.SrcPort == 443 or tcp.SrcPort == 2053 or tcp.SrcPort == 2083 or tcp.SrcPort == 2087 or tcp.SrcPort == 2096 or tcp.SrcPort == 8443) and (tcp.Rst or (tcp.PayloadLength > 5 \
    and tcp.Payload[0] == 0x16 and tcp.Payload[1] == 0x03 and tcp.Payload[5] == 0x02))";
pub const FILTER_WIDE: &str = "inbound and (tcp.SrcPort == 443 or tcp.SrcPort == 2053 or tcp.SrcPort == 2083 or tcp.SrcPort == 2087 or tcp.SrcPort == 2096 or tcp.SrcPort == 8443) and tcp.Rst";
pub const HANDSHAKE_WINDOW_MS: u64 = 3000;

#[derive(Default)]
pub struct OutcomeStats {
    pub resets: AtomicU64,
    pub handshake_resets: AtomicU64,
    pub answered: AtomicU64,
    pub last_reset_delay_ms: AtomicU64,
}

pub struct OutcomeHandler {
    pub stats: OutcomeStats,
    pub tracker: Arc<SplitTracker>,
    pub extra: Arc<ExtraPorts>,
}

impl Handler for OutcomeHandler {
    fn name(&self) -> &'static str {
        "Ölçüm"
    }
    fn filters(&self) -> (&'static str, Option<&'static str>) {
        (FILTER_NARROW, Some(FILTER_WIDE))
    }
    fn flags(&self) -> u64 {
        crate::windivert::FLAG_SNIFF
    }
    fn on_packet(&self, _io: &Io, pkt: &mut [u8], _addr: &mut Address) {
        let Some(p) = packet::parse(pkt) else { return };
        if !p.is_tcp() || p.version != 4 {
            return;
        }
        let rst = pkt[p.transport_offset + 13] & 0x04 != 0;
        let server = p.src_v4(pkt);
        // Korunmadan gecen ek port baglantisi: sonucu izle, erken RST engel belirtisidir.
        if p.src_port != 443 {
            if let Some(at) = self.extra.tracker.resolve((server, p.src_port), p.dst_port) {
                if rst && crate::clock::now_ms().saturating_sub(at) <= crate::service::OUTCOME_TIMEOUT_MS {
                    self.extra.protect("el sıkışmada kesildi");
                }
                return;
            }
        }
        if rst {
            self.stats.resets.fetch_add(1, Relaxed);
            let tracked = self.tracker.resolve((server, p.src_port), p.dst_port);
            if crate::log::tracing() {
                let ago = tracked.map_or(String::from("izlenmeyen"), |at| format!("bölmeden {} ms sonra", crate::clock::now_ms().saturating_sub(at)));
                crate::log::trace(format!("RST  {}:{} -> port {} ({ago})", std::net::Ipv4Addr::from(server), p.src_port, p.dst_port));
            }
            if let Some(at) = tracked {
                let delay = crate::clock::now_ms().saturating_sub(at);
                if delay <= HANDSHAKE_WINDOW_MS {
                    self.stats.last_reset_delay_ms.store(delay, Relaxed);
                    self.stats.handshake_resets.fetch_add(1, Relaxed);
                }
            }
        } else if tls::is_server_hello(p.payload(pkt)) {
            let tracked = self.tracker.resolve((server, p.src_port), p.dst_port);
            if crate::log::tracing() {
                let ago = tracked.map_or(String::from("bölünmemiş bağlantı"), |at| format!("bölmeden {} ms sonra", crate::clock::now_ms().saturating_sub(at)));
                crate::log::trace(format!("YANIT {}:{} -> port {} ({ago})", std::net::Ipv4Addr::from(server), p.src_port, p.dst_port));
            }
            if tracked.is_some() {
                self.stats.answered.fetch_add(1, Relaxed);
            }
        }
    }
}
