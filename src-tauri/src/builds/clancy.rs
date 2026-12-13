//! Clancy (ka1qux/clancy-larp): zip com `bin\clancy.exe` e o launcher dele. O Flamingo chama o
//! `clancy.exe` direto, como o README da Clancy ensina em "Running without the launcher"; saves e
//! cache ficam na pasta da versão (`data\` e `cache\`), como no launcher oficial.

use crate::controller::Escolha;
use crate::model::Preset;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const EXE: &str = "clancy.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct ClancyInstall {
    pub root: PathBuf,
}

impl ClancyInstall {
    pub fn detect(root: &Path) -> Option<ClancyInstall> {
        root.join("bin").join(EXE).is_file().then(|| ClancyInstall { root: root.to_path_buf() })
    }
    pub fn exe(&self) -> PathBuf {
        self.root.join("bin").join(EXE)
    }
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
    /// A saída do `clancy.exe` (o mesmo registro de fps que o larp escreve).
    pub fn log_path(&self) -> PathBuf {
        self.logs_dir().join("flamingo-saida.txt")
    }
    /// "1.8.3" (do FLAMINGO-TAG.txt gravado na instalação), senão o sufixo da pasta `clancy-`.
    pub fn version(&self) -> String {
        if let Some(tag) = crate::install::installed_tag(&self.root) {
            return crate::github::display_version(&tag);
        }
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_prefix("clancy-").filter(|v| !v.is_empty()).unwrap_or("?").to_owned()
    }
}

/// `run <jogo>\game_scarlett_master.exe --execute --console series-s|series-x -- -skipToIIS`.
pub fn args(preset: Preset, game: &Path) -> Vec<OsString> {
    let console = if preset == Preset::SeriesX { "series-x" } else { "series-s" };
    let mut a: Vec<OsString> = vec!["run".into(), game.join("game_scarlett_master.exe").into_os_string()];
    a.extend(["--execute", "--console", console, "--", "-skipToIIS"].map(OsString::from));
    a
}

/// Pastas da versão e os controles. Gráficos e FPS ficam no menu da Clancy (F10).
pub fn plan_env(i: &ClancyInstall, c: &Escolha) -> Vec<(String, OsString)> {
    let mut env: Vec<(String, OsString)> = vec![
        ("CLANCY_DATA_DIR".into(), i.data_dir().into_os_string()),
        ("CLANCY_CACHE_DIR".into(), i.cache_dir().into_os_string()),
    ];
    let mut set = |k: &str, v: &str| env.push((k.to_owned(), OsString::from(v)));
    // A imagem do tamanho da tela, como o README da Clancy recomenda sem o launcher.
    set("CLANCY_DISPLAY_SIZE", "host");
    // A sensibilidade do mouse fica no menu da Clancy: a escala dela não é a do larp.
    if let Some(p) = c.prompts {
        set("CLANCY_PROMPTS", p);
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
    fn detect_needs_bin_clancy_exe() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("clancy-1.8.3");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        assert!(ClancyInstall::detect(&root).is_none());
        std::fs::write(root.join("bin").join(EXE), "x").unwrap();
        let i = ClancyInstall::detect(&root).unwrap();
        assert_eq!(i.version(), "1.8.3");
        std::fs::write(root.join(crate::install::TAG_FILE), "v1.8.4").unwrap();
        assert_eq!(i.version(), "1.8.4");
    }

    #[test]
    fn args_run_the_game_with_the_console() {
        let a = args(Preset::SeriesX, Path::new(r"C:\G"));
        assert_eq!(a[0], OsString::from("run"));
        assert_eq!(a[1], OsString::from(r"C:\G\game_scarlett_master.exe"));
        assert!(a.windows(2).any(|w| w[0] == "--console" && w[1] == "series-x"));
        assert!(args(Preset::SeriesS, Path::new(r"C:\G")).windows(2).any(|w| w[0] == "--console" && w[1] == "series-s"));
    }

    #[test]
    fn env_points_to_the_version_folder() {
        let i = ClancyInstall { root: PathBuf::from(r"C:\B\clancy-1.8.3") };
        let env = plan_env(&i, &Escolha::default());
        assert_eq!(val(&env, "CLANCY_DATA_DIR"), Some(r"C:\B\clancy-1.8.3\data"));
        assert_eq!(val(&env, "CLANCY_CACHE_DIR"), Some(r"C:\B\clancy-1.8.3\cache"));
        assert_eq!(val(&env, "CLANCY_DISPLAY_SIZE"), Some("host"));
        assert_eq!(val(&env, "CLANCY_PROMPTS"), None);
    }
}
