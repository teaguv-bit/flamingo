//! VODKA (skuza-oss/vodka): zip com `vodka.exe` (baseado no larp) e o launcher dele. O Flamingo chama
//! `vodka.exe run … --execute` direto, como o README do VODKA mostra em "Command line", e passa as
//! pastas e os controles como variáveis `LARP_*`. Dados, saves, cache e logs ficam em
//! `%LOCALAPPDATA%\vodka` (o padrão dele, `%LOCALAPPDATA%\larp`, poderia ser de outra build);
//! `D3D12\` e `fsr\` ficam ao lado do exe.

use crate::controller::Escolha;
use crate::model::Preset;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const EXE: &str = "vodka.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct VodkaInstall {
    pub root: PathBuf,
    /// `%LOCALAPPDATA%\vodka`: dados, saves, cache e logs, iguais para todas as versões.
    pub home: PathBuf,
}

/// `%LOCALAPPDATA%\vodka`.
pub fn default_home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("vodka")
}

impl VodkaInstall {
    pub fn detect(root: &Path) -> Option<VodkaInstall> {
        Self::detect_with_home(root, default_home())
    }
    pub fn detect_with_home(root: &Path, home: PathBuf) -> Option<VodkaInstall> {
        root.join(EXE).is_file().then(|| VodkaInstall { root: root.to_path_buf(), home })
    }
    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.home.join("cache")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.home.join("logs")
    }
    pub fn log_path(&self) -> PathBuf {
        self.logs_dir().join("flamingo-saida.txt")
    }
    /// "0.7.0" (do FLAMINGO-TAG.txt gravado na instalação), senão o sufixo da pasta `vodka-`.
    pub fn version(&self) -> String {
        if let Some(tag) = crate::install::installed_tag(&self.root) {
            return crate::github::display_version(&tag);
        }
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_prefix("vodka-").filter(|v| !v.is_empty()).unwrap_or("?").to_owned()
    }
}

/// `run <jogo>\game_scarlett_master.exe --execute --console series-s|series-x -- -skipToIIS`.
pub fn args(preset: Preset, game: &Path) -> Vec<OsString> {
    crate::builds::clancy::args(preset, game)
}

/// Pastas e controles. Gráficos, FPS e modo de tela ficam no menu do jogo (F10).
pub fn plan_env(i: &VodkaInstall, c: &Escolha) -> Vec<(String, OsString)> {
    let mut env: Vec<(String, OsString)> = vec![
        ("LARP_DATA_DIR".into(), i.data_dir().into_os_string()),
        ("LARP_CACHE_DIR".into(), i.cache_dir().into_os_string()),
        ("LARP_FSR_PATH".into(), i.root.join("fsr").into_os_string()),
    ];
    let mut set = |k: &str, v: &str| env.push((k.to_owned(), OsString::from(v)));
    set("LARP_DS_TRIGGERS", "1");
    if let Some(p) = c.prompts {
        set("LARP_PROMPTS", p);
    }
    if let Some(m) = c.mouse_sens {
        set("LARP_MOUSE_SENS", &m.to_string());
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val<'a>(env: &'a [(String, OsString)], k: &str) -> Option<&'a str> {
        env.iter().rev().find(|(n, _)| n == k).and_then(|(_, v)| v.to_str())
    }

    #[test]
    fn detect_and_version() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("vodka-0.7.0");
        std::fs::create_dir_all(&root).unwrap();
        assert!(VodkaInstall::detect_with_home(&root, d.path().join("h")).is_none());
        std::fs::write(root.join(EXE), "x").unwrap();
        let i = VodkaInstall::detect_with_home(&root, d.path().join("h")).unwrap();
        assert_eq!(i.version(), "0.7.0");
        assert_eq!(i.log_path(), d.path().join("h").join("logs").join("flamingo-saida.txt"));
    }

    #[test]
    fn env_uses_its_own_home() {
        let i = VodkaInstall { root: PathBuf::from(r"C:\B\vodka-0.7.0"), home: PathBuf::from(r"C:\L\vodka") };
        let env = plan_env(&i, &Escolha { prompts: Some("xbox"), mouse_sens: None });
        assert_eq!(val(&env, "LARP_DATA_DIR"), Some(r"C:\L\vodka\data"));
        assert_eq!(val(&env, "LARP_CACHE_DIR"), Some(r"C:\L\vodka\cache"));
        assert_eq!(val(&env, "LARP_PROMPTS"), Some("xbox"));
        assert_eq!(val(&env, "LARP_MOUSE_SENS"), None);
        assert_eq!(val(&env, "LARP_FSR_PATH"), Some(r"C:\B\vodka-0.7.0\fsr"));
        let a = args(Preset::SeriesS, Path::new(r"C:\G"));
        assert_eq!(a[0], OsString::from("run"));
        assert!(a.windows(2).any(|w| w[0] == "--console" && w[1] == "series-s"));
    }
}
