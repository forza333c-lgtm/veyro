//! Pencere icin bellek-ici olay listesi (son 200 satir), istege bagli dosya (--log) ve health.log.
//! Paket basina kayit yok, gezinme gecmisi yok.

use crate::sync::LockExt;
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// Pencere yalnizca yeni olaylari ister.
    pub seq: u64,
    pub time: String,
    pub level: Level,
    pub text: String,
}

struct State {
    seq: u64,
    recent: VecDeque<Entry>,
    file: Option<File>,
    health: Option<Health>,
}

static STATE: Mutex<State> = Mutex::new(State { seq: 0, recent: VecDeque::new(), file: None, health: None });

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("VEYRO-RS")
}

/// Yerel saat (HH:MM:SS) ve tarih; Win32 GetLocalTime ile, ek crate olmadan.
pub fn local_time() -> (String, String) {
    let st = unsafe {
        let mut st = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st
    };
    (
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond),
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds),
    )
}

fn open_append(name: &str, max: u64) -> Option<File> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(name);
    if std::fs::metadata(&path).map(|m| m.len() > max).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join(format!("{name}.1")));
    }
    OpenOptions::new().create(true).append(true).open(path).ok()
}

pub fn enable_file() {
    let f = open_append("veyro.log", 4_000_000);
    STATE.locked().file = f;
    TRACE.store(true, std::sync::atomic::Ordering::Relaxed);
}

static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ayrintili zaman cizelgesi acik mi (`--log`)? Kapaliyken cagiranlar metni hic olusturmaz.
pub fn tracing() -> bool {
    TRACE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Yalnizca veyro.log'a, milisaniye damgali (pencereye ve health.log'a degil).
pub fn trace(text: impl AsRef<str>) {
    if !tracing() {
        return;
    }
    let (_, stamp) = local_time();
    if let Some(f) = STATE.locked().file.as_mut() {
        let _ = writeln!(f, "{stamp} [T +{}] {}", crate::clock::now_ms(), text.as_ref());
    }
}

/// health.log: 512 KB'ta tarihli arsive ayrilir (health-YYYYMMDD-HHMMSS.log), en yeni 16 arsiv saklanir (~8 MB; normal
/// kullanimda aylarca yeter). Orijinal VEYRO 1.2.5 ile ayni kural (LogArchive.cs). Izleme bitince eski "~1 MB, gerisi silinir"
/// davranisina donmek icin MAX_ARCHIVES = 1.
const ROTATE_AT: u64 = 512 * 1024;
const MAX_ARCHIVES: usize = 16;

struct Health {
    path: PathBuf,
    file: File,
    size: u64,
}

impl Health {
    fn open(path: PathBuf) -> Option<Self> {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
        let size = file.metadata().map_or(0, |m| m.len());
        Some(Health { path, file, size })
    }

    fn line(&mut self, stamp: &str, text: &str, rotate_at: u64, keep: usize) {
        if self.size > rotate_at {
            self.rotate(stamp, keep);
        }
        let l = format!("{stamp} {text}\n");
        if self.file.write_all(l.as_bytes()).is_ok() {
            self.size += l.len() as u64;
        }
    }

    /// Basarisiz olursa ayni dosyaya yazmaya devam edilir: kayit hic kesilmez.
    fn rotate(&mut self, stamp: &str, keep: usize) {
        self.size = 0; // basarisizsa her satirda degil, bir dosya boyu sonra yeniden denenir
        let d: String = stamp.chars().filter(char::is_ascii_digit).take(14).collect();
        let Some((dir, (day, time))) = self.path.parent().map(Path::to_path_buf).zip(d.split_at_checked(8)) else { return };
        let name = |i: u32| dir.join(if i == 0 { format!("health-{day}-{time}.log") } else { format!("health-{day}-{time}-{i}.log") });
        let Some(to) = (0..100).map(name).find(|p| !p.exists()) else { return };
        if std::fs::rename(&self.path, &to).is_err() {
            return;
        }
        if let Some(n) = Health::open(self.path.clone()) {
            *self = n;
        }
        let all = archives(&dir);
        for old in &all[..all.len().saturating_sub(keep)] {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// Arsivler, en eski basta (ad zamana gore siralanir). Alt klasorler (eski-kayitlar) ve baska dosyalar sayilmaz.
fn archives(dir: &Path) -> Vec<PathBuf> {
    let ours = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("health-2") && n.ends_with(".log")) && p.is_file();
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(ours).collect();
    v.sort();
    v
}

pub fn init_health_log() {
    let h = Health::open(data_dir().join("health.log"));
    STATE.locked().health = h;
}

fn write(level: Level, text: String) {
    let (time, stamp) = local_time();
    let mut s = STATE.locked();
    if let Some(f) = s.file.as_mut() {
        let _ = writeln!(f, "{stamp} [{level:?}] {text}");
    }
    if level != Level::Info {
        if let Some(h) = s.health.as_mut() {
            h.line(&stamp, &format!("[{level:?}] {text}"), ROTATE_AT, MAX_ARCHIVES);
        }
    }
    s.seq += 1;
    let seq = s.seq;
    s.recent.push_back(Entry { seq, time, level, text });
    while s.recent.len() > 200 {
        s.recent.pop_front();
    }
}

/// Yalnizca health.log'a (pencereye degil).
pub fn event(text: &str) {
    let (_, stamp) = local_time();
    if let Some(h) = STATE.locked().health.as_mut() {
        h.line(&stamp, text, ROTATE_AT, MAX_ARCHIVES);
    }
}

pub fn info(t: impl Into<String>) {
    write(Level::Info, t.into())
}
pub fn ok(t: impl Into<String>) {
    write(Level::Ok, t.into())
}
pub fn warn(t: impl Into<String>) {
    write(Level::Warn, t.into())
}
pub fn error(t: impl Into<String>) {
    write(Level::Error, t.into())
}

/// `seq`'ten sonra eklenen olaylar (en eski basta).
pub fn since(seq: u64) -> Vec<Entry> {
    STATE.locked().recent.iter().filter(|e| e.seq > seq).cloned().collect()
}

#[allow(dead_code)]
pub fn unix_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
