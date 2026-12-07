//! ReVictory for RX 7000 (VGLALALA/ReVictory-RDNA3), release v3.6+: um único exe, baseado no larp.
//! O Flamingo chama `run … --execute` direto (sem a janela dele, que se atualiza sozinha) e passa
//! as escolhas como variáveis `LARP_*`, como a janela oficial faz.

use crate::controller::Escolha;
use crate::model::{FpsCap, Preset, UserSettings, WindowMode};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const EXE: &str = "ReVictory-RDNA3.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct RevictoryInstall {
    pub root: PathBuf,
    /// `%LOCALAPPDATA%\revictory`: dados, saves, cache e logs (os mesmos da janela oficial).
    pub home: PathBuf,
}

/// `%LOCALAPPDATA%\revictory`.
pub fn default_home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("revictory")
}

impl RevictoryInstall {
    pub fn detect(root: &Path) -> Option<RevictoryInstall> {
        Self::detect_with_home(root, default_home())
    }

    pub fn detect_with_home(root: &Path, home: PathBuf) -> Option<RevictoryInstall> {
        root.join(EXE).is_file().then(|| RevictoryInstall { root: root.to_path_buf(), home })
    }

    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir().join("7952987A").join("settings.ini")
    }
    pub fn log_path(&self) -> PathBuf {
        self.home.join("logs").join("launcher-output.txt")
    }

    /// "3.6" (do FLAMINGO-TAG.txt gravado na instalação), senão o sufixo da pasta `revictory-`.
    pub fn version(&self) -> String {
        if let Some(tag) = crate::install::installed_tag(&self.root) {
            return crate::github::display_version(&tag);
        }
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_prefix("revictory-").filter(|v| !v.is_empty()).unwrap_or("?").to_owned()
    }
}

/// Argumentos de `run`: Padrão e Series S usam o perfil Series S; Series X o dele.
pub fn args(preset: Preset, game: &Path) -> Vec<OsString> {
    let console = if preset == Preset::SeriesX { "series-x" } else { "series-s" };
    let mut a: Vec<OsString> = vec!["run".into(), game.join("game_scarlett_master.exe").into_os_string()];
    a.extend(["--execute", "--console", console, "--", "-skipToIIS"].map(OsString::from));
    a
}

/// Variáveis para o jogo. Series S/X: só as fixas e o modo de janela (o resto de fábrica).
pub fn plan_env(preset: Preset, s: &UserSettings, data_dir: &Path, c: &Escolha) -> Vec<(String, OsString)> {
    let mut env: Vec<(String, OsString)> = vec![("LARP_DATA_DIR".into(), data_dir.as_os_str().to_owned())];
    let mut set = |k: &str, v: &str| env.push((k.to_owned(), OsString::from(v)));
    // O que a janela oficial do ReVictory sempre liga.
    set("LARP_DS_TRIGGERS", "1");
    set("LARP_TRAINER", "1");
    set("LARP_ENV_START_ONLY", "1");
    if s.modo == WindowMode::TelaCheia {
        set("LARP_DISPLAY_MODE", "borderless");
    }
    if let Some(p) = c.prompts {
        set("LARP_PROMPTS", p);
    }
    if let Some(m) = c.mouse_sens {
        set("LARP_MOUSE_SENS", &m.to_string());
    }
    if preset == Preset::Padrao {
        set(
            "LARP_FRAME_RATE",
            match s.fps {
                FpsCap::F30 => "30",
                FpsCap::F40 => "40",
                FpsCap::F60 => "60",
            },
        );
        if s.geracao_quadros {
            set("LARP_FRAME_GENERATION", "2");
            set("LARP_FRAME_GENERATOR", "fsr");
        }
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
    fn padrao_env_is_our_best() {
        let env = plan_env(Preset::Padrao, &UserSettings::nosso_melhor_larp(), Path::new(r"C:\D\data"), &Escolha::default());
        assert_eq!(val(&env, "LARP_DATA_DIR"), Some(r"C:\D\data"));
        assert_eq!(val(&env, "LARP_DS_TRIGGERS"), Some("1"));
        assert_eq!(val(&env, "LARP_TRAINER"), Some("1"));
        assert_eq!(val(&env, "LARP_ENV_START_ONLY"), Some("1"));
        assert_eq!(val(&env, "LARP_FRAME_GENERATION"), Some("2"));
        assert_eq!(val(&env, "LARP_FRAME_GENERATOR"), Some("fsr"));
        assert_eq!(val(&env, "LARP_FRAME_RATE"), Some("30"));
        assert_eq!(val(&env, "LARP_DISPLAY_MODE"), None);
    }

    #[test]
    fn padrao_without_framegen_and_fullscreen() {
        let mut s = UserSettings::nosso_melhor_larp();
        s.geracao_quadros = false;
        s.fps = FpsCap::F60;
        s.modo = WindowMode::TelaCheia;
        let env = plan_env(Preset::Padrao, &s, Path::new("d"), &Escolha::default());
        assert_eq!(val(&env, "LARP_FRAME_GENERATION"), None);
        assert_eq!(val(&env, "LARP_FRAME_RATE"), Some("60"));
        assert_eq!(val(&env, "LARP_DISPLAY_MODE"), Some("borderless"));
    }

    #[test]
    fn series_x_is_factory() {
        let mut s = UserSettings::nosso_melhor_larp();
        s.modo = WindowMode::TelaCheia;
        let env = plan_env(Preset::SeriesX, &s, Path::new("d"), &Escolha::default());
        assert_eq!(val(&env, "LARP_FRAME_GENERATION"), None);
        assert_eq!(val(&env, "LARP_FRAME_RATE"), None);
        assert_eq!(val(&env, "LARP_DISPLAY_MODE"), Some("borderless"));
        assert_eq!(val(&env, "LARP_DS_TRIGGERS"), Some("1"));
        let a = args(Preset::SeriesX, Path::new(r"C:\G"));
        assert_eq!(
            a,
            ["run", r"C:\G\game_scarlett_master.exe", "--execute", "--console", "series-x", "--", "-skipToIIS"]
                .map(OsString::from)
        );
        assert!(args(Preset::Padrao, Path::new(r"C:\G")).contains(&OsString::from("series-s")));
        assert!(args(Preset::SeriesS, Path::new(r"C:\G")).contains(&OsString::from("series-s")));
    }

    #[test]
    fn controls_go_to_env() {
        let c = Escolha { prompts: Some("playstation"), mouse_sens: Some(0.003) };
        let env = plan_env(Preset::SeriesS, &UserSettings::nosso_melhor_larp(), Path::new("d"), &c);
        assert_eq!(val(&env, "LARP_PROMPTS"), Some("playstation"));
        assert_eq!(val(&env, "LARP_MOUSE_SENS"), Some("0.003"));
        let none = plan_env(Preset::SeriesS, &UserSettings::nosso_melhor_larp(), Path::new("d"), &Escolha::default());
        assert_eq!(val(&none, "LARP_PROMPTS"), None);
        assert_eq!(val(&none, "LARP_MOUSE_SENS"), None);
    }

    #[test]
    fn accented_data_dir_survives() {
        let dir = Path::new(r"C:\Users\João Silva\AppData\Local\revictory\data");
        let env = plan_env(Preset::SeriesS, &UserSettings::nosso_melhor_larp(), dir, &Escolha::default());
        assert_eq!(val(&env, "LARP_DATA_DIR"), Some(r"C:\Users\João Silva\AppData\Local\revictory\data"));
    }

    #[test]
    fn detect_and_version() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("revictory-3.6");
        std::fs::create_dir_all(&root).unwrap();
        assert!(RevictoryInstall::detect_with_home(&root, d.path().join("home")).is_none());
        std::fs::write(root.join(EXE), "x").unwrap();
        let r = RevictoryInstall::detect_with_home(&root, d.path().join("home")).unwrap();
        assert_eq!(r.version(), "3.6");
        std::fs::write(root.join("FLAMINGO-TAG.txt"), "v3.7\n").unwrap();
        assert_eq!(r.version(), "3.7");
    }
}
