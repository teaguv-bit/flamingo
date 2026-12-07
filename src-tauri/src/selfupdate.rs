//! O Flamingo se atualiza sozinho: releases de `teaguv-bit/flamingo` com `Flamingo.exe` e
//! `Flamingo.exe.sig` (assinatura ed25519 em hex). Só aceita um exe assinado pela chave do dono.

use crate::github::{Asset, Release};
use std::io;
use std::path::{Path, PathBuf};

pub const REPO: &str = "teaguv-bit/flamingo";
pub const EXE: &str = "Flamingo.exe";
pub const SIG: &str = "Flamingo.exe.sig";

/// Chave pública do dono. A privada fica só no PC dele (nunca no repositório).
pub const CHAVE: [u8; 32] = [
    0xe1, 0x33, 0xfb, 0x79, 0xd9, 0x53, 0x04, 0x2b, 0xde, 0x81, 0x26, 0xe6, 0x40, 0x85, 0x20, 0xa1,
    0xc1, 0x14, 0x02, 0x57, 0x8b, 0x97, 0x00, 0xd2, 0xc3, 0x92, 0xdd, 0x49, 0xca, 0xb5, 0xab, 0x8a,
];

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(tag = "estado", content = "versao", rename_all = "snake_case")]
pub enum Resultado {
    EmDia,
    /// Tem versão nova, mas o jogo (ou uma instalação) está rodando: tenta de novo depois.
    Espera(String),
    /// O exe foi trocado: falta reabrir.
    Trocado(String),
}

/// Confere, baixa, confere a assinatura e troca o exe. `baixar` devolve os bytes de um arquivo
/// (já conferido pelo sha256 do GitHub).
pub fn atualizar(
    exe: &Path,
    atual: &str,
    releases: &[Release],
    ocupado: bool,
    pular: Option<&str>,
    chave: &[u8; 32],
    baixar: &dyn Fn(&Asset) -> Result<Vec<u8>, String>,
) -> Result<Resultado, String> {
    let Some(n) = nova_versao(releases, atual) else { return Ok(Resultado::EmDia) };
    if pular == Some(n.versao.as_str()) {
        return Ok(Resultado::EmDia);
    }
    if ocupado {
        return Ok(Resultado::Espera(n.versao));
    }
    let bytes = baixar(&n.exe)?;
    let sig = String::from_utf8_lossy(&baixar(&n.sig)?).into_owned();
    if !assinatura_ok(&bytes, &n.versao, &sig, chave) {
        return Err("A versão nova do Flamingo não tem a assinatura certa. Nada foi trocado.".into());
    }
    trocar(exe, &bytes).map_err(|e| format!("Não foi possível trocar o Flamingo.exe ({e})."))?;
    Ok(Resultado::Trocado(n.versao))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Novidade {
    pub versao: String,
    pub exe: Asset,
    pub sig: Asset,
}

/// A release mais nova que a `atual` (versão "0.4.0"; tags "v0.4.0"), com os dois arquivos.
pub fn nova_versao(releases: &[Release], atual: &str) -> Option<Novidade> {
    let num = |v: &str| -> Option<Vec<u64>> { v.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect() };
    let atual = num(atual)?;
    releases
        .iter()
        .filter(|r| !r.prerelease)
        .filter_map(|r| {
            let v = num(&r.tag)?;
            let exe = r.assets.iter().find(|a| a.name == EXE)?.clone();
            let sig = r.assets.iter().find(|a| a.name == SIG)?.clone();
            Some((v, Novidade { versao: r.tag.trim_start_matches('v').to_owned(), exe, sig }))
        })
        .filter(|(v, _)| *v > atual)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, n)| n)
}

/// `sig` = 64 bytes em hex (espaços e quebras de linha ignorados).
/// O que o dono assina: a versão junto com o exe (um exe antigo não passa por versão nova).
pub fn mensagem(versao: &str, exe: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(exe.len() + 32);
    m.extend_from_slice(b"flamingo-update");
    m.push(0);
    m.extend_from_slice(versao.as_bytes());
    m.push(0);
    m.extend_from_slice(exe);
    m
}

pub fn assinatura_ok(exe: &[u8], versao: &str, sig: &str, chave: &[u8; 32]) -> bool {
    use ed25519_dalek::{Signature, VerifyingKey};
    let limpo: String = sig.chars().filter(|c| !c.is_whitespace()).collect();
    let Ok(bytes) = hex::decode(limpo) else { return false };
    let Ok(bytes) = <[u8; 64]>::try_from(bytes.as_slice()) else { return false };
    let Ok(chave) = VerifyingKey::from_bytes(chave) else { return false };
    chave.verify_strict(&mensagem(versao, exe), &Signature::from_bytes(&bytes)).is_ok()
}

fn irmao(atual: &Path, sufixo: &str) -> PathBuf {
    let mut s = atual.as_os_str().to_owned();
    s.push(sufixo);
    PathBuf::from(s)
}

/// Põe `novo` no lugar do exe em uso (o Windows deixa renomear um exe aberto): o atual vira
/// `.old` e só some no próximo início. Se algo falhar, o atual volta.
pub fn trocar(atual: &Path, novo: &[u8]) -> io::Result<()> {
    let (new, old) = (irmao(atual, ".new"), irmao(atual, ".old"));
    std::fs::write(&new, novo)?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(atual, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&new, atual) {
        // Só apaga o .new se o antigo voltou: nunca fica sem Flamingo.exe.
        if std::fs::rename(&old, atual).is_ok() {
            let _ = std::fs::remove_file(&new);
        }
        return Err(e);
    }
    Ok(())
}

/// Apaga o `.old` da troca anterior (no início, quando ele já não está em uso).
pub fn limpar(atual: &Path) {
    let _ = std::fs::remove_file(irmao(atual, ".old"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn asset(name: &str) -> Asset {
        Asset { name: name.into(), size: 1, sha256: Some("ab".into()), url: format!("https://x/{name}") }
    }

    fn rel(tag: &str, pre: bool, names: &[&str]) -> Release {
        Release {
            tag: tag.into(),
            titulo: tag.into(),
            resumo: String::new(),
            recompila: false,
            publicada: String::new(),
            prerelease: pre,
            assets: names.iter().map(|n| asset(n)).collect(),
        }
    }

    #[test]
    fn picks_newest_signed_stable_release() {
        let rs = vec![
            rel("v0.5.0", true, &[EXE, SIG]),
            rel("v0.4.1", false, &[EXE]),
            rel("v0.4.0", false, &[EXE, SIG]),
            rel("v0.3.0", false, &[EXE, SIG]),
        ];
        let n = nova_versao(&rs, "0.3.0").unwrap();
        assert_eq!(n.versao, "0.4.0");
        assert_eq!(n.exe.name, EXE);
        assert_eq!(n.sig.name, SIG);
        assert_eq!(nova_versao(&rs, "0.4.0"), None);
        assert_eq!(nova_versao(&rs, "0.10.0"), None);
        assert_eq!(nova_versao(&[rel("v0.10.0", false, &[EXE, SIG])], "0.9.0").unwrap().versao, "0.10.0");
    }

    #[test]
    fn signature_must_match_owner_key() {
        let chave = SigningKey::from_bytes(&[7; 32]);
        let publica = chave.verifying_key().to_bytes();
        let exe = b"um exe".to_vec();
        let sig = hex::encode(chave.sign(&mensagem("0.4.0", &exe)).to_bytes());
        assert!(assinatura_ok(&exe, "0.4.0", &format!("{sig}\r\n"), &publica));
        assert!(!assinatura_ok(b"outro exe", "0.4.0", &sig, &publica));
        // um exe antigo republicado com outra versão não passa
        assert!(!assinatura_ok(&exe, "9.9.9", &sig, &publica));
        let outra = SigningKey::from_bytes(&[9; 32]).verifying_key().to_bytes();
        assert!(!assinatura_ok(&exe, "0.4.0", &sig, &outra));
        assert!(!assinatura_ok(&exe, "0.4.0", "lixo", &publica));
    }

    fn setup(sig_de: &[u8]) -> (tempfile::TempDir, PathBuf, Vec<Release>, [u8; 32], String) {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join(EXE);
        std::fs::write(&exe, "velho").unwrap();
        let chave = SigningKey::from_bytes(&[7; 32]);
        let sig = hex::encode(chave.sign(&mensagem("0.4.0", sig_de)).to_bytes());
        (d, exe, vec![rel("v0.4.0", false, &[EXE, SIG])], chave.verifying_key().to_bytes(), sig)
    }

    #[test]
    fn update_swaps_only_a_signed_exe() {
        let (_d, exe, rs, publica, sig) = setup(b"novo");
        let baixar = |a: &Asset| Ok(if a.name == SIG { sig.clone().into_bytes() } else { b"novo".to_vec() });
        assert_eq!(atualizar(&exe, "0.3.0", &rs, false, None, &publica, &baixar), Ok(Resultado::Trocado("0.4.0".into())));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "novo");
    }

    #[test]
    fn auto_mode_never_retries_the_same_version() {
        let (_d, exe, rs, publica, _) = setup(b"novo");
        let baixar = |_: &Asset| -> Result<Vec<u8>, String> { panic!("já tentou a 0.4.0") };
        assert_eq!(atualizar(&exe, "0.3.0", &rs, false, Some("0.4.0"), &publica, &baixar), Ok(Resultado::EmDia));
    }

    #[test]
    fn tampered_exe_is_refused() {
        let (_d, exe, rs, publica, sig) = setup(b"novo");
        let baixar = |a: &Asset| Ok(if a.name == SIG { sig.clone().into_bytes() } else { b"virus".to_vec() });
        assert!(atualizar(&exe, "0.3.0", &rs, false, None, &publica, &baixar).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "velho");
    }

    #[test]
    fn busy_waits_without_downloading() {
        let (_d, exe, rs, publica, _) = setup(b"novo");
        let baixar = |_: &Asset| -> Result<Vec<u8>, String> { panic!("não pode baixar com o jogo aberto") };
        assert_eq!(atualizar(&exe, "0.3.0", &rs, true, None, &publica, &baixar), Ok(Resultado::Espera("0.4.0".into())));
        assert_eq!(atualizar(&exe, "0.4.0", &rs, true, None, &publica, &baixar), Ok(Resultado::EmDia));
    }

    /// Antes de publicar: `FLAMINGO_EXE=<exe assinado> cargo test real_signature -- --ignored`.
    #[test]
    #[ignore]
    fn real_signature_matches_embedded_key() {
        let exe = std::path::PathBuf::from(std::env::var_os("FLAMINGO_EXE").expect("FLAMINGO_EXE"));
        let bytes = std::fs::read(&exe).unwrap();
        let sig = std::fs::read_to_string(irmao(&exe, ".sig")).unwrap();
        assert!(assinatura_ok(&bytes, env!("CARGO_PKG_VERSION"), &sig, &CHAVE));
        assert!(!assinatura_ok(&bytes, "9.9.9", &sig, &CHAVE));
    }

    #[test]
    fn swap_keeps_old_until_next_start() {
        let d = tempfile::tempdir().unwrap();
        let atual = d.path().join(EXE);
        std::fs::write(&atual, "velho").unwrap();
        trocar(&atual, b"novo").unwrap();
        assert_eq!(std::fs::read_to_string(&atual).unwrap(), "novo");
        assert_eq!(std::fs::read_to_string(d.path().join("Flamingo.exe.old")).unwrap(), "velho");
        // segunda troca na mesma sessão: o .old anterior é substituído
        trocar(&atual, b"mais novo").unwrap();
        assert_eq!(std::fs::read_to_string(&atual).unwrap(), "mais novo");
        limpar(&atual);
        assert!(!d.path().join("Flamingo.exe.old").exists());
        assert!(!d.path().join("Flamingo.exe.new").exists());
    }
}
