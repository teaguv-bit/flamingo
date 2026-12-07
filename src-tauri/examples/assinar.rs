//! Assina um Flamingo.exe para publicar (só no PC do dono). A chave privada fica cifrada com
//! senha (Argon2 + ChaCha20-Poly1305): sem a senha, o arquivo não serve para nada.
//!
//! Uso:
//!   cargo run --example assinar -- proteger <chave-privada.bin> <chave.cifrada>  (pede a senha 2x)
//!   cargo run --example assinar -- publica  <chave.cifrada>                      (mostra a chave pública)
//!   cargo run --example assinar -- assinar  <chave.cifrada> <Flamingo.exe>       (grava Flamingo.exe.sig)
//!   cargo run --example assinar -- assinar-lista <chave.cifrada> <estaveis.json> (grava estaveis.json.sig)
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

fn abrir(caminho: &str) -> SigningKey {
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

    #[test]
    fn same_key_encrypts_differently_each_time() {
        assert_ne!(cifrar(&[7; 32], "senha12345"), cifrar(&[7; 32], "senha12345"));
    }
}
