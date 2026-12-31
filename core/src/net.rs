//! HTTPS indirme. Android 4.4'un eski TLS'i ve sertifikalari yerine rustls + gomulu kok sertifikalar.
use ring::digest::{Context, SHA256};
use std::{fs::{self, File, OpenOptions}, io::{Read, Seek, SeekFrom, Write}, sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, sync::Mutex, time::Duration};

pub static DONE: AtomicU64 = AtomicU64::new(0);
pub static CANCEL: AtomicBool = AtomicBool::new(false);

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(30)).https_only(true).redirects(8).user_agent("carHarita").build()
}
fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(404, _) => "Dosya sunucuda yok (404)".into(),
        ureq::Error::Status(c, _) => format!("Sunucu hatası ({c})"),
        ureq::Error::Transport(t) => {
            let s = t.to_string();
            if s.contains("NotValidYet") || s.contains("Expired") { "Güvenli bağlantı kurulamadı: cihazın tarih ve saatini kontrol edin".into() }
            else { "İnternet bağlantısı kurulamadı".into() }
        }
    }
}

/// Kucuk metin dosyasi (surum bilgisi).
pub fn text(url: &str) -> Result<String, String> {
    let mut s = String::new();
    agent().get(url).call().map_err(explain)?.into_reader().take(64 << 10).read_to_string(&mut s).map_err(|_| "Bağlantı kesildi".to_string())?;
    Ok(s)
}

const CHUNK: u64 = 8 << 20;
const WORKERS: usize = 6;

/// `path`.part dosyasina parca parca, ayni anda birkac baglantiyla indirir (GitHub baglanti basina hizi sinirlar),
/// dogrular, sonra yerine tasir. Biten parcalar `path`.part.map'te tutulur; yarim kalan indirme devam eder.
pub fn fetch(url: &str, path: &str, size: u64, sha256: &str) -> Result<(), String> { fetch_with(url, path, size, sha256, CHUNK) }

fn fetch_with(url: &str, path: &str, size: u64, sha256: &str, chunk: u64) -> Result<(), String> {
    CANCEL.store(false, Relaxed);
    let (part, map) = (format!("{path}.part"), format!("{path}.part.map"));
    let disk = |e: std::io::Error| if e.raw_os_error() == Some(28) { "Depolama alanı yetersiz".to_string() } else { format!("Dosya yazılamadı: {e}") };
    let count = size.div_ceil(chunk) as usize;
    let len = |i: usize| chunk.min(size - i as u64 * chunk);
    let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let done = match fs::read(&map) {
        Ok(m) if m.len() == count && have > 0 => m,
        // Harita dosyasi yoksa .part bastan sona yazilmis eski turdendir.
        _ => (0..count).map(|i| (have <= size && i as u64 * chunk + len(i) <= have) as u8).collect(),
    };
    DONE.store((0..count).filter(|i| done[*i] == 1).map(len).sum(), Relaxed);
    let todo: Vec<usize> = (0..count).filter(|i| done[*i] != 1).collect();
    if !todo.is_empty() {
        OpenOptions::new().create(true).write(true).truncate(false).open(&part).map_err(disk)?;
        fs::write(&map, &done).map_err(disk)?;
        let (next, done, failed) = (AtomicU64::new(0), Mutex::new(done), Mutex::new(None::<String>));
        let agent = agent();
        std::thread::scope(|s| for _ in 0..WORKERS.min(todo.len()) {
            s.spawn(|| {
                let work = || -> Result<(), String> {
                    let mut f = OpenOptions::new().write(true).open(&part).map_err(disk)?;
                    let mut b = vec![0u8; 64 << 10];
                    while let Some(&i) = todo.get(next.fetch_add(1, Relaxed) as usize) {
                        let (start, len) = (i as u64 * chunk, len(i));
                        let (mut got, mut tries) = (0, 0);
                        while got < len {
                            if CANCEL.load(Relaxed) { return Err("Durduruldu".into()); }
                            if failed.lock().unwrap().is_some() { return Ok(()); }
                            let before = got;
                            let r = piece(&agent, url, start + got, start + len, &mut f, &mut b, &mut got);
                            if let Err((e, fatal)) = r {
                                if CANCEL.load(Relaxed) { return Err("Durduruldu".into()); }
                                // Ilerledikce sabirli ol, takilirsa birak.
                                tries = if got > before { 1 } else { tries + 1 };
                                if fatal || tries > 4 { return Err(e); }
                                std::thread::sleep(Duration::from_millis(500 * tries));
                            }
                        }
                        // Araba kontagi her an kapanabilir: once veri diske, sonra isaret.
                        f.sync_data().map_err(disk)?;
                        let mut d = done.lock().unwrap();
                        d[i] = 1;
                        fs::write(&map, &*d).map_err(disk)?;
                    }
                    Ok(())
                };
                if let Err(e) = work() { failed.lock().unwrap().get_or_insert(e); }
            });
        });
        if let Some(e) = failed.into_inner().unwrap() { return Err(e); }
    }
    if hash(&part).map_err(|e| e.to_string())? != sha256.to_ascii_lowercase() {
        let _ = fs::remove_file(&part);
        let _ = fs::remove_file(&map);
        return Err("İndirilen dosya bozuk, yeniden deneyin".into());
    }
    fs::rename(&part, path).map_err(|e| format!("Dosya taşınamadı: {e}"))?;
    let _ = fs::remove_file(&map);
    Ok(())
}

/// [from, to) araligini yazar; `got` kadari yazildi. Hata: (mesaj, yeniden denemek bosuna mi)
fn piece(agent: &ureq::Agent, url: &str, from: u64, to: u64, f: &mut File, b: &mut [u8], got: &mut u64) -> Result<(), (String, bool)> {
    let r = agent.get(url).set("Range", &format!("bytes={from}-{}", to - 1)).call().map_err(|e| { let fatal = matches!(e, ureq::Error::Status(404, _)); (explain(e), fatal) })?;
    if r.status() != 206 { return Err(("Sunucu parçalı indirmeyi desteklemiyor".into(), true)); }
    f.seek(SeekFrom::Start(from)).map_err(|e| (e.to_string(), true))?;
    let mut body = r.into_reader().take(to - from);
    loop {
        if CANCEL.load(Relaxed) { return Err(("Durduruldu".into(), true)); }
        let n = body.read(b).map_err(|_| ("Bağlantı kesildi".to_string(), false))?;
        if n == 0 { return if from + (to - from) == f.stream_position().unwrap_or(0) { Ok(()) } else { Err(("Bağlantı kesildi".into(), false)) }; }
        f.write_all(&b[..n]).map_err(|e| (if e.raw_os_error() == Some(28) { "Depolama alanı yetersiz".to_string() } else { format!("Dosya yazılamadı: {e}") }, true))?;
        *got += n as u64;
        DONE.fetch_add(n as u64, Relaxed);
    }
}

fn hash(path: &str) -> std::io::Result<String> {
    let mut c = Context::new(&SHA256);
    let mut f = File::open(path)?;
    let mut b = vec![0u8; 256 << 10];
    loop { let n = f.read(&mut b)?; if n == 0 { break; } c.update(&b[..n]); }
    Ok(c.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(n: &str) -> String { let d = std::env::temp_dir().join(format!("carharita-{}-{n}", std::process::id())); d.to_string_lossy().into_owned() }
    const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    #[test]
    fn complete_part_is_verified_and_moved() {
        let p = tmp("ok");
        fs::write(format!("{p}.part"), "abc").unwrap();
        fetch("https://invalid.invalid/", &p, 3, SHA_ABC).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"abc");
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn corrupt_part_is_deleted() {
        let p = tmp("bad");
        fs::write(format!("{p}.part"), "abd").unwrap();
        assert!(fetch("https://invalid.invalid/", &p, 3, SHA_ABC).is_err());
        assert!(!std::path::Path::new(&p).exists() && !std::path::Path::new(&format!("{p}.part")).exists());
    }
    /// Gercek ag: yarim dosyadan devam (cargo test -- --ignored)
    #[test]
    #[ignore]
    fn resumes_over_https() {
        let url = "https://raw.githubusercontent.com/trxyazilimgit/rkpx3-car-map/main/core/assets/LICENSE-Apache-2.0.txt";
        let p = tmp("net");
        let full = fs::read("assets/LICENSE-Apache-2.0.txt").unwrap();
        let remote = text(url).unwrap();
        fs::write(&p, &remote).unwrap();
        let sha = hash(&p).unwrap();
        assert!(full.len() >= remote.len());
        fs::write(format!("{p}.part"), &remote.as_bytes()[..1000]).unwrap();
        fetch(url, &p, remote.len() as u64, &sha).unwrap();
        assert_eq!(fs::read(&p).unwrap(), remote.as_bytes());
        fs::remove_file(p).unwrap();
    }
    /// Gercek ag: ortasinda delik olan indirme tamamlanir
    #[test]
    #[ignore]
    fn parallel_fills_the_gaps() {
        let base = "https://github.com/trxyazilimgit/rkpx3-car-map/releases/download/v0.4/";
        let info = text(&format!("{base}surum.json")).unwrap();
        let field = |k: &str| info.split(&format!("\"{k}\": ")).nth(1).unwrap().split([',', '\n']).next().unwrap().trim_matches('"').to_string();
        let (size, sha, p) = (field("size").parse::<u64>().unwrap(), field("sha256"), tmp("par"));
        fetch_with(&format!("{base}carHarita.apk"), &p, size, &sha, 1 << 20).unwrap();
        let mut b = fs::read(&p).unwrap();
        b[(2 << 20)..(3 << 20)].fill(0);
        fs::write(format!("{p}.part"), &b).unwrap();
        let mut m = vec![1u8; size.div_ceil(1 << 20) as usize];
        m[2] = 0;
        fs::write(format!("{p}.part.map"), m).unwrap();
        fetch_with(&format!("{base}carHarita.apk"), &p, size, &sha, 1 << 20).unwrap();
        assert!(!std::path::Path::new(&format!("{p}.part.map")).exists());
        fs::remove_file(p).unwrap();
    }
}
