//! Assina um Flamingo.exe para publicar (só no PC do dono). A chave privada fica cifrada com
//! senha (Argon2 + ChaCha20-Poly1305): sem a senha, o arquivo não serve para nada.
//!
//! Uso:
//!   cargo run --example assinar -- proteger <chave-privada.bin> <chave.cifrada>  (pede a senha 2x)
//!   cargo run --example assinar -- publica  <chave.cifrada>                      (mostra a chave pública)
//!   cargo run --example assinar -- assinar  <chave.cifrada> <Flamingo.exe>       (grava Flamingo.exe.sig)
//!   cargo run --example assinar -- assinar-lista <chave.cifrada> <estaveis.json> (grava estaveis.json.sig)
//!   cargo run --example assinar -- prender-windows <chave.cifrada>               (senha 1x; grava chave.windows)
//!
//! Com `chave.windows` ao lado da cifrada (DPAPI: só esta conta do Windows, neste PC, abre), assinar
//! não pede senha.
use ed25519_dalek::{Signer, SigningKey};

const MAGICO: &[u8; 6] = b"FLKEY1";

/// MAGICO + sal(16) + nonce(12) + semente cifrada(32 + 16 de autenticação).
fn cifrar(semente: &[u8; 32], senha: &str) -> Vec<u8> {
    use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng, rand_core::RngCore};
    use chacha20poly1305::ChaCha20Poly1305;
    let mut sal = [0u8; 16];
    OsRng.fill_bytes(&mut sal);
    let cifra = ChaCha20Poly1305::new(&derivar(senha, &sal).into());
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let cifrado = cifra.encrypt(&nonce, semente.as_slice()).expect("cifrar");
    [MAGICO.as_slice(), &sal, &nonce, &cifrado].concat()
}

/// None com senha errada ou arquivo mexido.
fn decifrar(arquivo: &[u8], senha: &str) -> Option<[u8; 32]> {
    use chacha20poly1305::aead::{Aead, KeyInit};
    use chacha20poly1305::{ChaCha20Poly1305, Nonce};
    let resto = arquivo.strip_prefix(MAGICO.as_slice())?;
    if resto.len() != 16 + 12 + 32 + 16 {
        return None;
    }
    let (sal, resto) = resto.split_at(16);
    let (nonce, cifrado) = resto.split_at(12);
    let cifra = ChaCha20Poly1305::new(&derivar(senha, sal).into());
    cifra.decrypt(Nonce::from_slice(nonce), cifrado).ok()?.try_into().ok()
}

/// Argon2id (padrão da biblioteca: 19 MiB, 2 passadas): adivinhar a senha fica caro.
fn derivar(senha: &str, sal: &[u8]) -> [u8; 32] {
    let mut chave = [0u8; 32];
    argon2::Argon2::default().hash_password_into(senha.as_bytes(), sal, &mut chave).expect("argon2");
    chave
}

fn senha(pergunta: &str) -> String {
    rpassword::prompt_password(pergunta).expect("não consegui ler a senha")
}

/// Entropia extra do DPAPI: outro programa que só chame CryptUnprotectData sem ela não abre a chave.
const ENTROPIA: &[u8] = b"flamingo-chave-de-assinatura";

/// A chave presa ao Windows mora ao lado da cifrada com senha: `chave.windows`.
fn caminho_windows(cifrada: &std::path::Path) -> std::path::PathBuf {
    cifrada.with_file_name("chave.windows")
}

/// DPAPI (CryptProtectData, conta do usuário): só esta conta do Windows, neste PC, abre.
#[cfg(windows)]
fn dpapi(dados: &[u8], proteger: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    let entrada = CRYPT_INTEGER_BLOB { cbData: dados.len() as u32, pbData: dados.as_ptr() as *mut u8 };
    let entropia = CRYPT_INTEGER_BLOB { cbData: ENTROPIA.len() as u32, pbData: ENTROPIA.as_ptr() as *mut u8 };
    let mut saida = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: blobs válidos durante a chamada; a saída é alocada pelo Windows e liberada com LocalFree.
    unsafe {
        let ok = if proteger {
            let nome: Vec<u16> = "Flamingo".encode_utf16().chain([0]).collect();
            CryptProtectData(&entrada, nome.as_ptr(), &entropia, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut saida)
        } else {
            CryptUnprotectData(&entrada, std::ptr::null_mut(), &entropia, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut saida)
        };
        if ok == 0 || saida.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(saida.pbData, saida.cbData as usize).to_vec();
        LocalFree(saida.pbData as HLOCAL);
        Some(v)
    }
}

#[cfg(not(windows))]
fn dpapi(_: &[u8], _: bool) -> Option<Vec<u8>> {
    None
}

/// `chave.cifrada` ou `chave.windows`: com a presa ao Windows ao lado, abre sem pedir senha.
fn abrir(caminho: &str) -> SigningKey {
    let windows = if caminho.ends_with(".windows") {
        std::path::PathBuf::from(caminho)
    } else {
        caminho_windows(std::path::Path::new(caminho))
    };
    if let Ok(presa) = std::fs::read(&windows) {
        match dpapi(&presa, false).and_then(|s| <[u8; 32]>::try_from(s).ok()) {
            Some(semente) => return SigningKey::from_bytes(&semente),
            None => {
                eprintln!("{} não abre nesta conta do Windows; usando a senha.", windows.display());
            }
        }
    }
    abrir_com_senha(caminho)
}

fn abrir_com_senha(caminho: &str) -> SigningKey {
    let arquivo = std::fs::read(caminho).expect("não achei a chave cifrada");
    let semente = decifrar(&arquivo, &senha("Senha da chave: ")).unwrap_or_else(|| {
        eprintln!("Senha errada (ou arquivo da chave mexido). Nada foi assinado.");
        std::process::exit(1)
    });
    SigningKey::from_bytes(&semente)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("proteger") => {
            let semente: [u8; 32] =
                std::fs::read(&args[1]).expect("chave").try_into().expect("a chave tem 32 bytes");
            let a = senha("Nova senha: ");
            if a.chars().count() < 8 {
                eprintln!("Use pelo menos 8 caracteres.");
                std::process::exit(1);
            }
            if a != senha("Repita a senha: ") {
                eprintln!("As senhas não batem. Nada foi gravado.");
                std::process::exit(1);
            }
            std::fs::write(&args[2], cifrar(&semente, &a)).expect("gravar");
            println!("Chave cifrada em {}", args[2]);
            println!("Pública: {}", hex::encode(SigningKey::from_bytes(&semente).verifying_key().to_bytes()));
        }
        Some("publica") => println!("{}", hex::encode(abrir(&args[1]).verifying_key().to_bytes())),
        Some("prender-windows") => {
            // Pede a senha uma última vez; daí em diante esta conta do Windows abre a chave sozinha.
            let chave = abrir_com_senha(&args[1]);
            let destino = caminho_windows(std::path::Path::new(&args[1]));
            let presa = dpapi(chave.as_bytes(), true).expect("o Windows não protegeu a chave");
            // Confere antes de gravar: a presa abre e é a mesma chave.
            assert_eq!(dpapi(&presa, false).as_deref(), Some(chave.as_bytes().as_slice()), "a chave presa não confere");
            std::fs::write(&destino, presa).expect("gravar chave.windows");
            println!("Chave presa ao Windows em {} (a cifrada com senha continua como cópia).", destino.display());
            println!("Pública: {}", hex::encode(chave.verifying_key().to_bytes()));
        }
        Some("assinar") => {
            let chave = abrir(&args[1]);
            let exe = std::fs::read(&args[2]).expect("exe");
            // Assina a versão junto (a deste código, que é a do exe compilado agora).
            let versao = env!("CARGO_PKG_VERSION");
            let sig = hex::encode(chave.sign(&flamingo_lib::selfupdate::mensagem(versao, &exe)).to_bytes());
            std::fs::write(format!("{}.sig", args[2]), &sig).expect("gravar .sig");
            println!("versão {versao} assinada: {}.sig", args[2]);
        }
        Some("assinar-lista") => {
            let chave = abrir(&args[1]);
            let json = std::fs::read(&args[2]).expect("estaveis.json");
            let lista: flamingo_lib::estaveis::Lista = serde_json::from_slice(&json).expect("estaveis.json inválido");
            let sig = hex::encode(chave.sign(&flamingo_lib::estaveis::mensagem(&json)).to_bytes());
            std::fs::write(format!("{}.sig", args[2]), &sig).expect("gravar .sig");
            println!("lista série {} assinada: {}.sig", lista.serie, args[2]);
        }
        _ => eprintln!("uso: assinar proteger|publica|assinar|assinar-lista ..."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_password_opens_the_key() {
        let c = cifrar(&[7; 32], "uma senha boa");
        assert_eq!(&c[..6], MAGICO);
        assert_eq!(decifrar(&c, "uma senha boa"), Some([7; 32]));
    }

    #[test]
    fn wrong_password_or_tampered_file_fails() {
        let mut c = cifrar(&[7; 32], "uma senha boa");
        assert_eq!(decifrar(&c, "outra senha"), None);
        let ultimo = c.len() - 1;
        c[ultimo] ^= 1;
        assert_eq!(decifrar(&c, "uma senha boa"), None);
        assert_eq!(decifrar(b"lixo", "uma senha boa"), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_protects_and_opens_the_key() {
        let presa = dpapi(&[7; 32], true).unwrap();
        assert_ne!(presa, vec![7; 32]);
        assert_eq!(dpapi(&presa, false), Some(vec![7; 32]));
        let mut mexida = presa.clone();
        let meio = mexida.len() / 2;
        mexida[meio] ^= 1;
        assert_eq!(dpapi(&mexida, false), None);
    }

    #[test]
    fn same_key_encrypts_differently_each_time() {
        assert_ne!(cifrar(&[7; 32], "senha12345"), cifrar(&[7; 32], "senha12345"));
    }
}
