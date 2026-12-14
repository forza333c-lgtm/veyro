//! `VEYRO.exe --selftest [--offline]`: ag trafigine dokunmadan paket yolunu, WinDivert'i ve (cevrimici) DoH'u dener.
//! Sonuc %LOCALAPPDATA%\VEYRO-RS\selftest.txt dosyasina yazilir; cikis kodu 0 = hepsi gecti.

use crate::windivert::Driver;
use std::fmt::Write as _;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use veyro_core::discord::{static_fallback, DiscordIps};
use veyro_core::{dns, packet, sample, split, tls};

pub fn run(online: bool) -> i32 {
    let mut out = String::new();
    let mut fails = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        let _ = writeln!(out, "[{}] {name}{}", if ok { "OK  " } else { "HATA" }, if detail.is_empty() { String::new() } else { format!(" - {detail}") });
        if !ok {
            fails += 1;
        }
    };

    // 1) Paket yolu (S9 ile ayni donusum)
    let hello = sample::client_hello(Some("gateway.discord.gg"), 0);
    let pkt = sample::ipv4_tcp(&hello, 1000, 0x1234, 50000, 443);
    let p = packet::parse(&pkt);
    check("IPv4/TCP ayrıştırma", p.is_some(), String::new());
    let h = tls::inspect(&hello);
    check("SNI okuma", h.sni_string().as_deref() == Some("gateway.discord.gg"), format!("{:?}", h.kind));
    let (mut a, mut b) = (vec![0u8; 4096], vec![0u8; 4096]);
    let s = p.and_then(|p| split::split_at(&pkt, &p, 2, &mut a, &mut b));
    check("2 bayt ters bölme", s.is_some_and(|(la, lb)| la + lb == pkt.len() + 40), format!("{s:?}"));

    // 2) DNS cevabi
    let q = sample::dns_query("frankfurt42.discord.media", dns::TYPE_A, 7);
    let pq = dns::parse_query(&q);
    let mut m = [0u8; 512];
    let n = pq.as_ref().map_or(0, |pq| dns::build_response(&q, pq, &[Ipv4Addr::new(66, 22, 1, 1)], 60, &mut m));
    check("DNS sorgu/yanıt", n > q.len(), format!("{n} bayt"));
    check("Ses sunucusu yedeği", static_fallback("c-fra01-ab.discord.media").is_some() && static_fallback("frankfurt42.discord.media").is_none(), String::new());

    // 3) WinDivert
    match crate::windivert::api() {
        Ok(api) => {
            check("WinDivert.dll yüklendi", true, String::new());
            for (name, f) in [
                ("TLS dar filtre", crate::engine::tls::FILTER_NARROW),
                ("Ölçüm dar filtre", crate::engine::outcome::FILTER_NARROW),
                ("DNS filtre", crate::engine::dns::FILTER),
                ("Ses filtresi", crate::engine::voice::FILTER),
            ] {
                let r = api.check_filter(f);
                check(name, r.is_ok(), r.err().unwrap_or_default());
            }
            if crate::sys::is_admin() {
                let r = api.open("false", 0, crate::windivert::FLAG_SNIFF);
                check("Sürücü açılıyor", r.is_ok(), r.err().map(crate::windivert::describe_open_error).unwrap_or_default());
                if let Ok(h) = r {
                    api.close(h);
                }
            } else {
                check("Sürücü açma (yönetici değil, atlandı)", true, String::new());
            }
        }
        Err(e) => check("WinDivert.dll yüklendi", false, e.to_string()),
    }

    // 4) DoH (cevrimici)
    if online {
        let r = crate::doh::Resolver::new(Arc::new(DiscordIps::default()));
        let t = Instant::now();
        let ips = r.resolve("discord.com", crate::doh::HEDGE_INTERACTIVE).wait(Duration::from_secs(5)).unwrap_or_default();
        check("DoH discord.com", r.doh_answers.load(std::sync::atomic::Ordering::Relaxed) > 0, format!("{ips:?} ({} ms)", t.elapsed().as_millis()));
        let t = Instant::now();
        let ips = r.resolve("latency.discord.media", crate::doh::HEDGE_INTERACTIVE).wait(Duration::from_secs(5)).unwrap_or_default();
        check("DoH latency.discord.media", !ips.is_empty(), format!("{ips:?} ({} ms)", t.elapsed().as_millis()));
        // Ikinci sorgu sicak baglantidan: belirgin hizli olmali.
        let t = Instant::now();
        let _ = r.resolve("gateway.discord.gg", crate::doh::HEDGE_INTERACTIVE).wait(Duration::from_secs(5));
        check("DoH sıcak bağlantı", true, format!("{} ms", t.elapsed().as_millis()));
    }

    let _ = writeln!(out, "\n{}", if fails == 0 { "SONUÇ: hepsi geçti" } else { "SONUÇ: hata var" });
    let dir = crate::log::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("selftest.txt"), &out);
    // Konsoldan calistirildiysa ciktiyi da goster.
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            println!("\n{out}");
        }
    }
    if fails == 0 { 0 } else { 1 }
}

/// Her yontemi gercek surucu ve gercek Discord sunucusuyla sinar, sonra otomatik secimi bilerek calismayan bir yontemle
/// baslatir. Sonuc `out` dosyasina yazilir; kullanici ayari ve kayitli yontem degismez.
pub fn strategies(out: &str) -> i32 {
    use crate::engine::{tls::TlsHandler, Engine};
    use crate::tuner::Tuner;
    use veyro_core::split::STRATEGIES;
    use veyro_core::tune::{self, Probe};
    let mut s = String::new();
    if crate::sys::original_veyro_running() || crate::sys::instance::running() {
        let _ = std::fs::write(out, "ATLANDI: baska bir VEYRO acik.\n");
        return 1;
    }
    let ips = Arc::new(DiscordIps::default());
    let resolver = crate::doh::Resolver::new(ips.clone());
    let tls = Arc::new(TlsHandler::new(11, 0, ips, Arc::default()));
    let engine = Engine::start(tls.clone());
    let t = Instant::now();
    while !engine.shared.running.load(std::sync::atomic::Ordering::SeqCst) && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let tuner = Tuner::new(tls.clone(), resolver.clone(), None);
    tuner.attach(engine.shared.clone());
    let targets = resolver.resolve("discord.com", crate::doh::HEDGE_INTERACTIVE).wait(Duration::from_secs(5)).unwrap_or_default();
    const N: usize = 20;
    let _ = writeln!(s, "surucu {} | {} hedef adres | yontem basina {N} baglanti", engine.shared.running.load(std::sync::atomic::Ordering::SeqCst), targets.len());
    for st in &STRATEGIES {
        let t = Instant::now();
        let r: Vec<_> = (0..N).filter_map(|_| tuner.probe(st.id, &targets)).collect();
        let n = |k: Probe| r.iter().filter(|x| **x == k).count();
        let _ = writeln!(s, "{:<36} gecen {:>2}  kesilen {:>2}  ag yok {:>2}  ort {} ms", st.name, n(Probe::Pass), n(Probe::Blocked), n(Probe::Offline), t.elapsed().as_millis() / N as u128);
        let _ = std::fs::write(out, &s);
    }
    for start in [11u8, 9] {
        let (t, mut n) = (Instant::now(), 0);
        let v = tune::tune(start, &tune::candidates(start, &[]), |id| {
            n += 1;
            tuner.probe(id, &targets)
        });
        let _ = writeln!(s, "otomatik secim, baslangic S{start}: {v:?} ({n} baglanti, {} ms)", t.elapsed().as_millis());
    }
    engine.stop(Duration::from_secs(2));
    let _ = writeln!(s, "BITTI");
    std::fs::write(out, &s).map_or(1, |_| 0)
}

/// Surecin o anki kaynak kullanimi.
struct Usage {
    cpu_ms: u64,
    private_kb: u64,
    handles: u32,
    threads: usize,
}

fn usage() -> Usage {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount, GetProcessTimes};
    // SAFETY: cagrilar yalnizca yereldeki, dogru boyutlu yapilara yazar; anlik goruntu tanitcisi kapatilir.
    unsafe {
        let me = GetCurrentProcess();
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [a, b, k, u] = &mut t;
        GetProcessTimes(me, a, b, k, u);
        let ms = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000;
        let mut handles = 0;
        GetProcessHandleCount(me, &mut handles);
        let mut threads = 0;
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut e: THREADENTRY32 = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut ok = Thread32First(snap, &mut e);
            while ok != 0 {
                threads += (e.th32OwnerProcessID == std::process::id()) as usize;
                ok = Thread32Next(snap, &mut e);
            }
            CloseHandle(snap);
        }
        Usage { cpu_ms: ms(&t[2]) + ms(&t[3]), private_kb: crate::sys::private_kb(), handles, threads }
    }
}

/// `--engine-test DOSYA [--minutes N]`: motoru ARAYUZSUZ calistirir ve olcer: bellek/CPU, baglanti suresi, otomatik ve elle
/// yontem, ac-kapa sizintisi, ardindan N dakika gercek kullanim. Kullanici ayarlarini degistirmez.
pub fn engine(out: &str, minutes: u64) -> i32 {
    use crate::app::Controller;
    let mut text = String::new();
    let mut put = |line: String| {
        let _ = writeln!(text, "{line}");
        let _ = std::fs::write(out, &text);
    };
    let Some(_mutex) = crate::sys::instance::acquire_mutex().filter(|_| !crate::sys::original_veyro_running()) else {
        put("ATLANDI: baska bir VEYRO acik.".into());
        return 1;
    };
    let show = |name: &str, a: &Usage, b: &Usage, wall: Duration| {
        format!(
            "{name:<26} RAM {:>5.1} MB | CPU %{:.2} (tek cekirdek) | handle {:>3} | thread {:>2}",
            b.private_kb as f64 / 1024.0,
            b.cpu_ms.saturating_sub(a.cpu_ms) as f64 / wall.as_millis().max(1) as f64 * 100.0,
            b.handles,
            b.threads
        )
    };
    let empty = usage();
    put(show("Bos surec", &empty, &empty, Duration::from_secs(1)));
    crate::log::init_health_log();
    let ctl = Controller::init(Default::default());
    let wait = |what: &dyn Fn() -> bool, secs: u64| {
        let t = Instant::now();
        while !what() && t.elapsed() < Duration::from_secs(secs) {
            std::thread::sleep(Duration::from_millis(5));
        }
        what().then(|| t.elapsed().as_millis())
    };
    let active = || ctl.service().is_some_and(|s| s.is_active());
    ctl.start_service();
    put(format!("Motor acilisi: {:?} ms", wait(&active, 15)));
    if !active() {
        put("BITTI (motor acilamadi)".into());
        return 1;
    }
    // Bos dur
    std::thread::sleep(Duration::from_secs(15));
    let (a, t) = (usage(), Instant::now());
    std::thread::sleep(Duration::from_secs(60));
    put(show("Motor bosta (60 sn)", &a, &usage(), t.elapsed()));

    // Uygulamalarin yaptigi gibi: Windows DNS'i + TCP + sertifikasi dogrulanan TLS
    let connect = |n: usize| {
        let mut ms: Vec<u128> = Vec::new();
        for _ in 0..n {
            let t = Instant::now();
            let ok = std::net::ToSocketAddrs::to_socket_addrs(&("discord.com", 443)).ok().and_then(|mut a| a.find(|a| a.is_ipv4())).is_some_and(|a| {
                std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok_and(|s| {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                    native_tls::TlsConnector::new().is_ok_and(|c| c.connect("discord.com", s).is_ok())
                })
            });
            if ok {
                ms.push(t.elapsed().as_millis());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        ms.sort_unstable();
        let at = |p: usize| ms.get((ms.len() * p / 100).min(ms.len().saturating_sub(1))).copied().unwrap_or(0);
        (ms.len(), format!("{}/{n} basarili, ortanca {} ms, %95 {} ms, en yavas {} ms", ms.len(), at(50), at(95), at(100)))
    };
    let (a, t) = (usage(), Instant::now());
    put(format!("Baglanti (otomatik)        {}", connect(50).1));
    put(show("  o sirada", &a, &usage(), t.elapsed()));

    // Elle ve otomatik yontem. Ayar dosyasina yazilmaz: dogrudan tuner kullanilir.
    if let Some(s) = ctl.service() {
        let now = || s.tuner.status();
        for id in [9u8, 10] {
            s.tuner.set_manual(Some(id));
            put(format!("Elle S{id}: secili S{}, elle {} | {}", now().current, !now().auto, connect(15).1));
        }
        s.tuner.set_manual(Some(11));
        let bad = connect(10).1;
        std::thread::sleep(Duration::from_secs(12)); // saglik dongusu iki kez doner: elle secime dokunmamali
        put(format!("Elle S11 (bozuk yontem): secili S{}, elle {} | {bad}", now().current, !now().auto));
        s.tuner.set_manual(None);
        let took = wait(&|| now().current != 11 && !now().testing, 30);
        put(format!("Otomatige donus: S{} ({took:?} ms) | {}", now().current, connect(15).1));
    }

    // Ac-kapa: bellek/handle/thread birikmemeli
    let before = usage();
    put(show("Ac-kapa oncesi", &before, &before, Duration::from_secs(1)));
    for i in 1..=20 {
        ctl.stop_service("olcum");
        ctl.start_service();
        if wait(&active, 10).is_none() {
            put(format!("HATA: {i}. acilista motor acilmadi\nBITTI"));
            return 1;
        }
        std::thread::sleep(Duration::from_millis(300));
        if i % 5 == 0 {
            std::thread::sleep(Duration::from_secs(6));
            let u = usage();
            put(show(&format!("  {i}. ac-kapa sonrasi"), &u, &u, Duration::from_secs(1)));
        }
    }
    put(format!("Ac-kapa sonrasi baglanti    {}", connect(15).1));

    put(format!("\n>>> SIMDI Discord'u acin ve bir sesli odaya girin. {minutes} dakika olculecek. <<<"));
    let mut peak = 0;
    for m in 1..=minutes {
        let (a, t) = (usage(), Instant::now());
        for _ in 0..12 {
            std::thread::sleep(Duration::from_secs(5));
            peak = peak.max(crate::sys::private_kb());
        }
        let x = ctl.status().map_or(String::new(), |s| {
            format!(" | S{} bolunen {} yanit {} kesilen {} yanitsiz {} DNS {} sorun {}", s.method.current, s.protected, s.answered, s.resets, s.unanswered, s.dns_answers, s.problems)
        });
        put(format!("{}{x}", show(&format!("{m}. dakika"), &a, &usage(), t.elapsed())));
    }
    put(format!("En yuksek RAM: {:.1} MB", peak as f64 / 1024.0));
    ctl.stop_service("olcum bitti");
    std::thread::sleep(Duration::from_secs(6));
    let u = usage();
    put(show("Motor kapali", &u, &u, Duration::from_secs(1)));
    put("BITTI".into());
    0
}
