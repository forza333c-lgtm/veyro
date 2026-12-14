//! VEYRO cekirdegi: paket ayristirma, TLS ClientHello incelemesi, bolme stratejileri, DNS mesajlari,
//! Discord alan adi / IP kurallari, DoH JSON ayristirma ve saglik degerlendirmesi.
//!
//! Bu crate hicbir I/O yapmaz ve `unsafe` icermez: tamamen birim testleriyle dogrulanir.
#![forbid(unsafe_code)]

pub mod discord;
pub mod dns;
pub mod doh_json;
pub mod health;
pub mod packet;
pub mod sample;
pub mod split;
pub mod tls;
pub mod tune;
