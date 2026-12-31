//! HTTPS indirme. Android 4.4'un eski TLS'i ve sertifikalari yerine rustls + gomulu kok sertifikalar.
use ring::digest::{Context, SHA256};
use std::{fs::{self, File, OpenOptions}, io::{Read, Write}, sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, time::Duration};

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

/// `path`.part dosyasina indirir, dogrular, sonra yerine tasir. Yarim dosyadan devam eder.
pub fn fetch(url: &str, path: &str, size: u64, sha256: &str) -> Result<(), String> {
    CANCEL.store(false, Relaxed);
    let part = format!("{path}.part");
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have > size { let _ = fs::remove_file(&part); have = 0; }
    DONE.store(have, Relaxed);
    if have < size {
        let mut req = agent().get(url);
        if have > 0 { req = req.set("Range", &format!("bytes={have}-")); }
        let r = req.call().map_err(explain)?;
        // Sunucu devam istegini yok saydiysa bastan yaz.
        if have > 0 && r.status() != 206 { have = 0; DONE.store(0, Relaxed); }
        let disk = |e: std::io::Error| if e.raw_os_error() == Some(28) { "Depolama alanı yetersiz".to_string() } else { format!("Dosya yazılamadı: {e}") };
        let mut f = OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(&part).map_err(disk)?;
        let mut body = r.into_reader().take(size - have + 1);
        let mut b = vec![0u8; 64 << 10];
        loop {
            if CANCEL.load(Relaxed) { return Err("Durduruldu".into()); }
            let n = body.read(&mut b).map_err(|_| "Bağlantı kesildi".to_string())?;
            if n == 0 { break; }
            f.write_all(&b[..n]).map_err(disk)?;
            DONE.fetch_add(n as u64, Relaxed);
        }
        f.sync_all().map_err(disk)?;
    }
    let got = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if got < size { return Err("Bağlantı kesildi".into()); }
    if hash(&part).map_err(|e| e.to_string())? != sha256.to_ascii_lowercase() {
        let _ = fs::remove_file(&part);
        return Err("İndirilen dosya bozuk, yeniden deneyin".into());
    }
    fs::rename(&part, path).map_err(|e| format!("Dosya taşınamadı: {e}"))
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
}
