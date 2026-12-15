//! Kullanici ayarlari: %LOCALAPPDATA%\VEYRO-RS\settings.json (yalnizca arayuz tercihleri).

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::*};

static TRAY: AtomicBool = AtomicBool::new(false);
/// GoodbyeDPI acikken ne yapilir: ASK (henuz sorulmadi; bekler gibi davranir), WAIT veya TOGETHER.
static GOODBYE: AtomicU8 = AtomicU8::new(ASK);
pub const ASK: u8 = 0;
pub const WAIT: u8 = 1;
pub const TOGETHER: u8 = 2;
/// Elle secilen baglanti yontemi; AUTO = otomatik.
static METHOD: AtomicU8 = AtomicU8::new(AUTO);
const AUTO: u8 = u8::MAX;

fn path() -> std::path::PathBuf {
    crate::log::data_dir().join("settings.json")
}

pub fn load() {
    if let Ok(t) = std::fs::read_to_string(path()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
            TRAY.store(v.get("tepsiSimgesi").and_then(|x| x.as_bool()).unwrap_or(false), Relaxed);
            let m = v.get("yontem").and_then(|x| x.as_u64()).filter(|id| (*id as usize) < veyro_core::split::STRATEGIES.len());
            METHOD.store(m.map_or(AUTO, |id| id as u8), Relaxed);
            GOODBYE.store(match v.get("goodbyeDpi").and_then(|x| x.as_str()) { Some("bekle") => WAIT, Some("birlikte") => TOGETHER, _ => ASK }, Relaxed);
        }
    }
}

pub fn save() {
    let _ = std::fs::create_dir_all(crate::log::data_dir());
    let _ = std::fs::write(path(), serde_json::json!({ "tepsiSimgesi": tray(), "yontem": method(),
        "goodbyeDpi": match goodbye() { WAIT => "bekle", TOGETHER => "birlikte", _ => "sor" } }).to_string());
}

pub fn method() -> Option<u8> {
    Some(METHOD.load(Relaxed)).filter(|m| *m != AUTO)
}

pub fn set_method(v: Option<u8>) {
    METHOD.store(v.unwrap_or(AUTO), Relaxed);
    save();
}

pub fn goodbye() -> u8 {
    GOODBYE.load(Relaxed)
}

pub fn set_goodbye(v: u8) {
    GOODBYE.store(if v <= TOGETHER { v } else { ASK }, Relaxed);
    save();
}

pub fn tray() -> bool {
    TRAY.load(Relaxed)
}

pub fn set_tray(v: bool) {
    TRAY.store(v, Relaxed);
    save();
}
