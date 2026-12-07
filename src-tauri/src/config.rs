//! O arquivo de configuração do próprio Flamingo: `%LOCALAPPDATA%\Flamingo\config.json`.

use crate::model::UserSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildEntry {
    pub path: PathBuf,
    pub settings: UserSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub game_dir: Option<PathBuf>,
    /// Onde o Flamingo instala builds (padrão `C:\Games\Flamingo\builds`).
    #[serde(default)]
    pub builds_dir: Option<PathBuf>,
    /// Tela Controles (vale para todas as builds).
    #[serde(default)]
    pub controles: crate::controller::Controles,
    /// Pasta de um save de teste (só no PC de quem testa; nunca vai no exe nem no repositório).
    #[serde(default)]
    pub save_de_teste: Option<PathBuf>,
    /// Builds e o próprio Flamingo se atualizam sozinhos (com o jogo fechado).
    #[serde(default = "sim")]
    pub auto_atualizar: bool,
    /// Última versão do Flamingo instalada pela atualização (o automático não tenta de novo).
    #[serde(default)]
    pub ultima_tentativa: Option<String>,
    /// Maior série da lista de estáveis já aceita (lista mais velha é recusada).
    #[serde(default)]
    pub serie_estaveis: u64,
    pub builds: BTreeMap<String, BuildEntry>,
    pub selected: Option<String>,
}

const FILE: &str = "config.json";

fn sim() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            game_dir: None,
            builds_dir: None,
            controles: Default::default(),
            save_de_teste: None,
            auto_atualizar: true,
            ultima_tentativa: None,
            serie_estaveis: 0,
            builds: Default::default(),
            selected: None,
        }
    }
}

impl Config {
    /// Arquivo ausente ou corrompido: configuração vazia (o corrompido é registrado no stderr).
    pub fn load(dir: &Path) -> Config {
        let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else { return Config::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("flamingo: config.json ilegível ({e}); começando do zero");
            Config::default()
        })
    }

    /// Escreve num arquivo temporário e renomeia, para nunca deixar um config.json pela metade.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("config.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, dir.join(FILE))
    }
}

impl Config {
    pub fn builds_dir(&self) -> PathBuf {
        self.builds_dir.clone().unwrap_or_else(|| {
            PathBuf::from(if modo_teste() { r"C:\Games\Flamingo-teste\builds" } else { r"C:\Games\Flamingo\builds" })
        })
    }
}

/// `Flamingo.exe --teste`: simula um PC novo (o do amigo). Config e builds separados, e as
/// instalações que já existem no PC não são adotadas.
pub fn modo_teste() -> bool {
    static TESTE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TESTE.get_or_init(|| std::env::args().any(|a| a == "--teste"))
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(if modo_teste() { "Flamingo-teste" } else { "Flamingo" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Config {
        let mut c = Config { game_dir: Some(PathBuf::from(r"C:\G\game")), ..Default::default() };
        c.builds.insert(
            "larp-amd".into(),
            BuildEntry { path: PathBuf::from(r"C:\B\larp"), settings: UserSettings::nosso_melhor_larp() },
        );
        c.selected = Some("larp-amd".into());
        c
    }

    #[test]
    fn config_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let c = sample();
        c.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()), c);
    }

    #[test]
    fn old_config_turns_auto_update_on() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"{"game_dir":null,"builds":{},"selected":null}"#).unwrap();
        let c = Config::load(dir.path());
        assert!(c.auto_atualizar);
        assert_eq!(c.save_de_teste, None);
        // PC novo (sem config.json): também ligado.
        assert!(Config::load(&dir.path().join("nada")).auto_atualizar);
    }

    #[test]
    fn corrupt_config_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), "{nope").unwrap();
        assert_eq!(Config::load(dir.path()), Config::default());
    }

    #[test]
    fn missing_config_gives_default_and_save_creates_dir() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Flamingo");
        assert_eq!(Config::load(&sub), Config::default());
        sample().save(&sub).unwrap();
        assert!(sub.join(FILE).exists());
    }
}
