//! Baixar um arquivo da release conferindo o sha256 enquanto baixa.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum DownloadError {
    Rede(String),
    Corrompido,
    Io(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::Rede(_) => write!(f, "Não foi possível baixar. Confira a internet e tente de novo."),
            DownloadError::Corrompido => write!(f, "O download veio corrompido. Tente de novo."),
            DownloadError::Io(_) => write!(f, "Não foi possível gravar o download (pouco espaço ou sem permissão na pasta de builds)."),
        }
    }
}

/// Copia `r` para `w` calculando o sha256; `progress(feito, total)` a cada bloco.
pub fn copy_verified(
    r: &mut dyn Read,
    w: &mut dyn Write,
    expected_sha256: &str,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| DownloadError::Rede(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        w.write_all(&buf[..n]).map_err(|e| DownloadError::Io(e.to_string()))?;
        done += n as u64;
        progress(done, total.max(done));
    }
    w.flush().map_err(|e| DownloadError::Io(e.to_string()))?;
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got.eq_ignore_ascii_case(expected_sha256.trim()) { Ok(()) } else { Err(DownloadError::Corrompido) }
}

/// Baixa para `<dest>.part` e só renomeia para `dest` se o hash bater. Em qualquer erro, apaga o `.part`.
pub fn download(
    url: &str,
    dest: &Path,
    sha256: &str,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    let part = part_path(dest);
    let result = (|| {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| DownloadError::Io(e.to_string()))?;
        }
        let mut resp = crate::github::agent()
            .get(url)
            .header("User-Agent", "Flamingo")
            .call()
            .map_err(|e| DownloadError::Rede(e.to_string()))?;
        let mut file = std::fs::File::create(&part).map_err(|e| DownloadError::Io(e.to_string()))?;
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        copy_verified(&mut reader, &mut file, sha256, total, progress)?;
        drop(file);
        std::fs::rename(&part, dest).map_err(|e| DownloadError::Io(e.to_string()))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn part_path(dest: &Path) -> PathBuf {
    let mut p = dest.as_os_str().to_owned();
    p.push(".part");
    PathBuf::from(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    // sha256("flamingo")
    const HASH: &str = "b47a0e0cd2fdfc7b1d5f36dab1d1d2c3a1ff2c6d5d2a7d0b8c2c76d5b2b8c2d1";

    fn real_hash(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn good_hash_passes_and_reports_progress() {
        let data = vec![7u8; 200_000];
        let mut out = Vec::new();
        let mut last = (0, 0);
        copy_verified(&mut data.as_slice(), &mut out, &real_hash(&data), data.len() as u64, &mut |a, b| last = (a, b))
            .unwrap();
        assert_eq!(out, data);
        assert_eq!(last, (200_000, 200_000));
    }

    #[test]
    fn wrong_hash_is_corrupt() {
        let data = b"flamingo".to_vec();
        let r = copy_verified(&mut data.as_slice(), &mut Vec::new(), HASH, 8, &mut |_, _| {});
        assert_eq!(r, Err(DownloadError::Corrompido));
    }

    #[test]
    fn hash_compare_ignores_case() {
        let data = b"abc".to_vec();
        let upper = real_hash(&data).to_uppercase();
        assert!(copy_verified(&mut data.as_slice(), &mut Vec::new(), &upper, 3, &mut |_, _| {}).is_ok());
    }

    #[test]
    fn network_error_text_is_plain_portuguese() {
        let msg = DownloadError::Rede("http status: 404 Not Found".into()).to_string();
        assert!(!msg.contains("404") && !msg.contains("Not Found"), "{msg}");
        assert!(msg.contains("internet"), "{msg}");
        let io = DownloadError::Io("Acesso negado. (os error 5)".into()).to_string();
        assert!(!io.contains("os error"), "{io}");
    }

    #[test]
    fn failed_download_leaves_no_part() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("x.zip");
        let r = download("http://127.0.0.1:9/nada.zip", &dest, HASH, 1, &mut |_, _| {});
        assert!(matches!(r, Err(DownloadError::Rede(_))));
        assert!(!part_path(&dest).exists());
        assert!(!dest.exists());
    }
}
