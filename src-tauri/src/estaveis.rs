//! Lista das versões estáveis (testadas pelo dono): `estaveis.json` no repositório do Flamingo,
//! assinada com a mesma chave do auto-update. Lista sem assinatura válida é ignorada.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const URL: &str = "https://raw.githubusercontent.com/teaguv-bit/flamingo/main/estaveis.json";
const ARQUIVO: &str = "estaveis.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estavel {
    pub tag: String,
    pub asset: String,
    pub sha256: String,
    pub tamanho: u64,
    /// A versão pede shaders e pipelines compilados do zero.
    #[serde(default)]
    pub recompila: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lista {
    /// Só cresce: uma lista com série menor que a já aceita é recusada.
    pub serie: u64,
    pub builds: BTreeMap<String, Estavel>,
}

/// O que é assinado: domínio próprio (uma assinatura de exe não serve aqui) + o json exato.
pub fn mensagem(json: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(json.len() + 18);
    m.extend_from_slice(b"flamingo-estaveis");
    m.push(0);
    m.extend_from_slice(json);
    m
}

pub fn verificar(json: &[u8], sig_hex: &str, chave: &[u8; 32]) -> Option<Lista> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let limpo: String = sig_hex.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes: [u8; 64] = hex::decode(limpo).ok()?.try_into().ok()?;
    let chave = VerifyingKey::from_bytes(chave).ok()?;
    chave.verify_strict(&mensagem(json), &Signature::from_bytes(&bytes)).ok()?;
    serde_json::from_slice(json).ok()
}

/// A lista mais nova aceitável: a do GitHub se for válida e não mais velha que a já aceita
/// (então ela é guardada); senão a guardada neste PC. Nenhuma das duas: `None`.
pub fn carregar(config_dir: &Path, baixar: &dyn Fn(&str) -> Result<Vec<u8>, String>, chave: &[u8; 32]) -> Option<Lista> {
    use crate::config::Config;
    let sig_url = format!("{URL}.sig");
    if let (Ok(json), Ok(sig)) = (baixar(URL), baixar(&sig_url)) {
        let sig = String::from_utf8_lossy(&sig).into_owned();
        if let Some(lista) = verificar(&json, &sig, chave) {
            let _lock = crate::app::config_lock();
            let mut cfg = Config::load(config_dir);
            if lista.serie >= cfg.serie_estaveis {
                let mut guardar = || -> std::io::Result<()> {
                    std::fs::create_dir_all(config_dir)?;
                    std::fs::write(config_dir.join(format!("{ARQUIVO}.sig")), &sig)?;
                    std::fs::write(config_dir.join(ARQUIVO), &json)?;
                    cfg.serie_estaveis = lista.serie;
                    cfg.save(config_dir)
                };
                if let Err(e) = guardar() {
                    eprintln!("flamingo: não consegui guardar a lista de estáveis ({e})");
                }
                return Some(lista);
            }
        }
    }
    let json = std::fs::read(config_dir.join(ARQUIVO)).ok()?;
    let sig = std::fs::read_to_string(config_dir.join(format!("{ARQUIVO}.sig"))).ok()?;
    verificar(&json, &sig, chave)
}

/// GET simples (sem login) de um arquivo do repositório.
pub fn baixar_raw(url: &str) -> Result<Vec<u8>, String> {
    let mut resp = crate::github::agent().get(url).header("User-Agent", "Flamingo").call().map_err(|e| e.to_string())?;
    resp.body_mut().with_config().limit(1024 * 1024).read_to_vec().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const JSON: &str = r#"{"serie":1,"builds":{"larp-amd":{"tag":"v2026.12.06-amd-4.5.1","asset":"larp-amd-fix-4.5.1.zip","sha256":"ab","tamanho":10,"recompila":true}}}"#;

    fn chave() -> SigningKey {
        SigningKey::from_bytes(&[7; 32])
    }

    fn assinar(json: &str) -> String {
        hex::encode(chave().sign(&mensagem(json.as_bytes())).to_bytes())
    }

    fn publica() -> [u8; 32] {
        chave().verifying_key().to_bytes()
    }

    fn serie(n: u64) -> String {
        JSON.replace("\"serie\":1", &format!("\"serie\":{n}"))
    }

    /// `baixar` que serve o json e a assinatura dados.
    fn servidor(json: String, sig: String) -> impl Fn(&str) -> Result<Vec<u8>, String> {
        move |url: &str| Ok(if url.ends_with(".sig") { sig.clone().into_bytes() } else { json.clone().into_bytes() })
    }

    fn offline(_: &str) -> Result<Vec<u8>, String> {
        Err("sem rede".into())
    }

    /// A lista publicada no repositório só cita builds do catálogo, com o arquivo certo de cada uma.
    #[test]
    fn lista_do_repo_bate_com_catalogo() {
        let l: Lista = serde_json::from_str(include_str!("../../estaveis.json")).unwrap();
        assert!(!l.builds.is_empty());
        for (id, e) in &l.builds {
            let src = crate::catalog::by_id(id).unwrap_or_else(|| panic!("{id} fora do catálogo"));
            assert!((src.asset)(&e.asset), "{id}: {} não é o arquivo da build", e.asset);
            assert_eq!(e.sha256.len(), 64, "{id}: sha256");
            assert!(e.tamanho > 0, "{id}: tamanho");
        }
    }

    #[test]
    fn verifica_lista_assinada() {
        let l = verificar(JSON.as_bytes(), &assinar(JSON), &publica()).unwrap();
        assert_eq!(l.serie, 1);
        assert_eq!(l.builds["larp-amd"].tag, "v2026.12.06-amd-4.5.1");
        assert!(l.builds["larp-amd"].recompila);
    }

    #[test]
    fn recusa_assinatura_de_exe() {
        let sig = hex::encode(chave().sign(&crate::selfupdate::mensagem("1", JSON.as_bytes())).to_bytes());
        assert!(verificar(JSON.as_bytes(), &sig, &publica()).is_none());
    }

    #[test]
    fn recusa_json_mexido() {
        let sig = assinar(JSON);
        let mexido = JSON.replace("4.5.1.zip", "4.5.2.zip");
        assert!(verificar(mexido.as_bytes(), &sig, &publica()).is_none());
    }

    #[test]
    fn carregar_guarda_e_usa_offline() {
        let d = tempfile::tempdir().unwrap();
        let on = servidor(JSON.into(), assinar(JSON));
        assert_eq!(carregar(d.path(), &on, &publica()).unwrap().serie, 1);
        assert!(d.path().join("estaveis.json").is_file());
        assert!(d.path().join("estaveis.json.sig").is_file());
        assert_eq!(carregar(d.path(), &offline, &publica()).unwrap().serie, 1);
    }

    #[test]
    fn carregar_recusa_serie_menor() {
        let d = tempfile::tempdir().unwrap();
        let dois = serie(2);
        carregar(d.path(), &servidor(dois.clone(), assinar(&dois)), &publica()).unwrap();
        let velha = carregar(d.path(), &servidor(JSON.into(), assinar(JSON)), &publica()).unwrap();
        assert_eq!(velha.serie, 2);
        assert_eq!(crate::config::Config::load(d.path()).serie_estaveis, 2);
    }

    /// Antes de publicar: `FLAMINGO_LISTA=<estaveis.json> cargo test real_list_signature -- --ignored`.
    #[test]
    #[ignore]
    fn real_list_signature() {
        let json = std::path::PathBuf::from(std::env::var_os("FLAMINGO_LISTA").expect("FLAMINGO_LISTA"));
        let bytes = std::fs::read(&json).unwrap();
        let sig = std::fs::read_to_string(format!("{}.sig", json.display())).unwrap();
        let lista = verificar(&bytes, &sig, &crate::selfupdate::CHAVE).expect("assinatura da lista não confere");
        println!("lista série {} ok", lista.serie);
    }

    #[test]
    fn carregar_ignora_lista_invalida() {
        let d = tempfile::tempdir().unwrap();
        let ruim = servidor(JSON.into(), "00".repeat(64));
        assert!(carregar(d.path(), &ruim, &publica()).is_none());
        assert!(!d.path().join("estaveis.json").exists());
    }
}
