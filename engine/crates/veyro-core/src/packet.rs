//! IPv4/IPv6 + TCP/UDP basliklari. Ofsetler IP basligina goredir.

#[inline]
pub fn be16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}
#[inline]
pub fn be32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
pub fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_be_bytes());
}
#[inline]
pub fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

pub const TCP: u8 = 6;
pub const UDP: u8 = 17;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PacketInfo {
    pub version: u8,
    pub ip_header_len: usize,
    pub total_len: usize,
    pub protocol: u8,
    pub transport_offset: usize,
    pub src_port: u16,
    pub dst_port: u16,
    pub payload_offset: usize,
    pub payload_len: usize,
}

impl PacketInfo {
    #[inline]
    pub fn is_tcp(&self) -> bool {
        self.protocol == TCP
    }
    #[inline]
    pub fn is_udp(&self) -> bool {
        self.protocol == UDP
    }
    #[inline]
    pub fn tcp_seq_offset(&self) -> usize {
        self.transport_offset + 4
    }
    #[inline]
    pub fn payload<'a>(&self, pkt: &'a [u8]) -> &'a [u8] {
        &pkt[self.payload_offset..self.payload_offset + self.payload_len]
    }
    /// Hedef IPv4 (host sirasi); IPv6 icin 0.
    #[inline]
    pub fn dst_v4(&self, pkt: &[u8]) -> u32 {
        if self.version == 4 { be32(pkt, 16) } else { 0 }
    }
    /// Kaynak IPv4 (host sirasi); IPv6 icin 0.
    #[inline]
    pub fn src_v4(&self, pkt: &[u8]) -> u32 {
        if self.version == 4 { be32(pkt, 12) } else { 0 }
    }
    pub fn is_loopback_dst(&self, pkt: &[u8]) -> bool {
        if self.version == 4 {
            return pkt[16] == 127;
        }
        pkt[24..39].iter().all(|&x| x == 0) && pkt[39] == 1
    }
}

/// IPv4/IPv6 + TCP/UDP ayristirir. Diger her sey veya tutarsiz uzunluklar icin `None`.
pub fn parse(b: &[u8]) -> Option<PacketInfo> {
    if b.len() < 20 {
        return None;
    }
    let version = b[0] >> 4;
    let (ip_len, total, proto) = match version {
        4 => {
            let ihl = ((b[0] & 0x0F) as usize) * 4;
            let total = be16(b, 2) as usize;
            if ihl < 20 || total < ihl || total > b.len() {
                return None;
            }
            if be16(b, 6) & 0x3FFF != 0 {
                return None; // IP parcasi: dokunma
            }
            (ihl, total, b[9])
        }
        6 => {
            if b.len() < 40 {
                return None;
            }
            let total = 40 + be16(b, 4) as usize;
            if total > b.len() {
                return None;
            }
            (40, total, b[6]) // uzanti basliklari gezilmez: oyle paketler dokunulmadan gecer
        }
        _ => return None,
    };
    let t = ip_len;
    match proto {
        TCP => {
            if t + 20 > total {
                return None;
            }
            let doff = ((b[t + 12] >> 4) as usize) * 4;
            if doff < 20 || t + doff > total {
                return None;
            }
            Some(PacketInfo {
                version,
                ip_header_len: ip_len,
                total_len: total,
                protocol: proto,
                transport_offset: t,
                src_port: be16(b, t),
                dst_port: be16(b, t + 2),
                payload_offset: t + doff,
                payload_len: total - t - doff,
            })
        }
        UDP => {
            if t + 8 > total {
                return None;
            }
            Some(PacketInfo {
                version,
                ip_header_len: ip_len,
                total_len: total,
                protocol: proto,
                transport_offset: t,
                src_port: be16(b, t),
                dst_port: be16(b, t + 2),
                payload_offset: t + 8,
                payload_len: total - t - 8,
            })
        }
        _ => None,
    }
}

pub fn ipv4_to_u32(ip: [u8; 4]) -> u32 {
    u32::from_be_bytes(ip)
}
