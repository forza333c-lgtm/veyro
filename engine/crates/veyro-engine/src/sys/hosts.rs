//! Eski UPT'nin hosts dosyasina biraktigi Discord blogunu yalnizca FARK EDER. VEYRO hosts'a (ve baska hicbir Windows sistem
//! dosyasina) yazmaz (tasarim geregi).

const BEGIN: &str = "# --- UNIVERSAL PACKET TOOL DISCORD HOSTS ---";

pub fn has_block() -> bool {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    std::fs::read(std::path::Path::new(&windir).join(r"System32\drivers\etc\hosts")).is_ok_and(|t| contains_block(&t))
}

fn contains_block(text: &[u8]) -> bool {
    text.windows(BEGIN.len()).any(|w| w == BEGIN.as_bytes())
}
