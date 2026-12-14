//! VEYRO motoru (Rust). Discord'a SNI tabanli DPI engeline ragmen ag seviyesinde erisim saglar. Discord hesabina giris
//! yapmaz, sifre/token istemez, mesaj veya hesap verisi okumaz: yalnizca Discord'un TLS ClientHello'sunu
//! yeniden bicimlendirir ve Discord DNS sorgularini cevaplar.
//!
//! Pencere orijinal VEYRO'nun WPF arayuzudur (`ui/`); motoru yalnizca `ffi.rs` islevleriyle kullanir.

mod app;
mod clock;
mod doh;
mod engine;
mod ffi;
mod log;
mod methods;
mod selftest;
mod service;
mod startup;
mod sync;
mod sys;
mod tuner;
mod windivert;
