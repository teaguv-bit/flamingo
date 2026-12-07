//! Assina um Flamingo.exe para publicar (só no PC do dono, que tem a chave privada).
//! Uso: cargo run --example assinar -- <chave-privada.bin> <Flamingo.exe>   -> grava Flamingo.exe.sig
//!      cargo run --example assinar -- <chave-privada.bin> --publica        -> mostra a chave pública
use ed25519_dalek::{Signer, SigningKey};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed: [u8; 32] = std::fs::read(&args[0]).expect("chave").try_into().expect("a chave tem 32 bytes");
    let chave = SigningKey::from_bytes(&seed);
    if args[1] == "--publica" {
        println!("{}", hex::encode(chave.verifying_key().to_bytes()));
        return;
    }
    let exe = std::fs::read(&args[1]).expect("exe");
    // Assina a versão junto (a deste código, que é a do exe compilado agora).
    let versao = env!("CARGO_PKG_VERSION");
    let sig = hex::encode(chave.sign(&flamingo_lib::selfupdate::mensagem(versao, &exe)).to_bytes());
    println!("versão {versao}");
    std::fs::write(format!("{}.sig", args[1]), &sig).expect("gravar .sig");
    println!("assinado: {}.sig", args[1]);
}
