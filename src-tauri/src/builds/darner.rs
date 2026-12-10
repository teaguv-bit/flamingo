//! Darner (tyr0nsur/Darner): um único `darner.exe`. Os botões escolhem o console (Series S/X); os
//! gráficos ficam no menu do próprio Darner (predefinição `custom`). Tudo vai pela linha de comando (`--set NOME=VALOR`); o
//! `darner-settings.txt` nunca é escrito (o dono usa o mesmo arquivo na build própria dele).

use crate::controller::Escolha;
use crate::model::Preset;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const EXE: &str = "darner.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct DarnerInstall {
    pub root: PathBuf,
    /// `%LOCALAPPDATA%\darner`: dados, saves, cache e logs.
    pub home: PathBuf,
}

pub fn default_home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("darner")
}

impl DarnerInstall {
    pub fn detect(root: &Path) -> Option<DarnerInstall> {
        Self::detect_with_home(root, default_home())
    }
    pub fn detect_with_home(root: &Path, home: PathBuf) -> Option<DarnerInstall> {
        root.join(EXE).is_file().then(|| DarnerInstall { root: root.to_path_buf(), home })
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.home.join("logs")
    }
    /// "2026.12.04.01" do FLAMINGO-TAG.txt, senão o sufixo da pasta `darner-`.
    pub fn version(&self) -> String {
        if let Some(tag) = crate::install::installed_tag(&self.root) {
            return crate::github::display_version(&tag);
        }
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_prefix("darner-").filter(|v| !v.is_empty()).unwrap_or("?").to_owned()
    }
}

/// O log de partida mais novo (`darner-play-AAAAMMDD-HHMMSS-pid.log`; o nome ordena pela data).
pub fn newest_play_log(logs: &Path) -> Option<PathBuf> {
    std::fs::read_dir(logs)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            n.starts_with("darner-play-") && n.ends_with(".log")
        })
        .max()
}

/// A base nova do Darner (v2026.12.10.01 em diante) não tem mais `play`/`--set`: abre com
/// `run "<jogo>" --console … --execute` e lê as escolhas de variáveis de ambiente.
pub fn base_nova(exe: &Path) -> bool {
    const MARCA: &[u8] = b"--console series-s";
    std::fs::read(exe).map(|b| b.windows(MARCA.len()).any(|w| w == MARCA)).unwrap_or(false)
}

/// Base nova: argumentos e variáveis de ambiente.
pub fn run_args(preset: Preset, game: &Path, c: &Escolha) -> (Vec<OsString>, Vec<(String, OsString)>) {
    let console = if preset == Preset::SeriesX { "series-x" } else { "series-s" };
    let a: Vec<OsString> = vec![
        "run".into(),
        game.join("game_scarlett_master.exe").into_os_string(),
        "--console".into(),
        console.into(),
        "--execute".into(),
    ];
    let mut env: Vec<(String, OsString)> =
        vec![("DARNER_UPDATE_CHECK".into(), "0".into()), ("DARNER_FIRST_START_PRELOAD".into(), "0".into())];
    if let Some(p) = c.prompts.filter(|p| *p != "keys") {
        env.push(("DARNER_PROMPTS".into(), p.into()));
    }
    if let Some(m) = c.mouse_sens {
        env.push(("DARNER_MOUSE_SENS".into(), m.to_string().into()));
    }
    (a, env)
}

/// `play "<jogo>" --set …`: o console do botão e as configurações do menu do Darner (`custom`).
pub fn args(preset: Preset, game: &Path, c: &Escolha) -> Vec<OsString> {
    let mut a: Vec<OsString> = vec!["play".into(), game.join("game_scarlett_master.exe").into_os_string()];
    let mut set = |v: String| {
        a.push("--set".into());
        a.push(v.into());
    };
    // Sem aviso de atualização e sem as perguntas da primeira vez (o Flamingo cuida disso).
    for v in ["DARNER_UPDATE_CHECK=0", "DARNER_MENU_AUTO_OFFERED=1", "DARNER_MENU_SETTINGS_VERSION=2", "DARNER_FIRST_START_PRELOAD=0"] {
        set(v.into());
    }
    set("DARNER_MENU_PRESET=custom".into());
    set(format!("DARNER_MENU_CONSOLE={}", if preset == Preset::SeriesX { "series-x" } else { "series-s" }));
    // O Darner só tem ícones de PlayStation e Xbox: com teclado, fica o padrão dele.
    if let Some(p) = c.prompts.filter(|p| *p != "keys") {
        set(format!("DARNER_PROMPTS={p}"));
    }
    if let Some(m) = c.mouse_sens {
        set(format!("DARNER_MOUSE_SENS={m}"));
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sets(a: &[OsString]) -> Vec<String> {
        a.windows(2).filter(|w| w[0] == "--set").map(|w| w[1].to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn buttons_pick_the_console_and_the_menu_keeps_the_rest() {
        let a = args(Preset::SeriesS, Path::new(r"C:\G"), &Escolha::default());
        assert_eq!(a[0], "play");
        assert_eq!(a[1], r"C:\G\game_scarlett_master.exe");
        assert_eq!(
            sets(&a),
            [
                "DARNER_UPDATE_CHECK=0",
                "DARNER_MENU_AUTO_OFFERED=1",
                "DARNER_MENU_SETTINGS_VERSION=2",
                "DARNER_FIRST_START_PRELOAD=0",
                "DARNER_MENU_PRESET=custom",
                "DARNER_MENU_CONSOLE=series-s"
            ]
        );
        let sx = sets(&args(Preset::SeriesX, Path::new("g"), &Escolha::default()));
        assert!(sx.contains(&"DARNER_MENU_CONSOLE=series-x".to_string()));
        assert!(!sx.iter().any(|v| v.starts_with("DARNER_FULLSCREEN")));
    }

    #[test]
    fn controls_go_to_set() {
        let c = Escolha { prompts: Some("playstation"), mouse_sens: Some(0.003) };
        let v = sets(&args(Preset::SeriesX, Path::new("g"), &c));
        assert!(v.contains(&"DARNER_PROMPTS=playstation".to_string()));
        assert!(v.contains(&"DARNER_MOUSE_SENS=0.003".to_string()));
    }

    #[test]
    fn new_base_uses_run_and_env() {
        let c = Escolha { prompts: Some("playstation"), mouse_sens: Some(0.003) };
        let (a, env) = run_args(Preset::SeriesX, Path::new(r"C:\G"), &c);
        assert_eq!(a, ["run", r"C:\G\game_scarlett_master.exe", "--console", "series-x", "--execute"]);
        let e: Vec<String> = env.iter().map(|(k, v)| format!("{k}={}", v.to_string_lossy())).collect();
        assert_eq!(e, ["DARNER_UPDATE_CHECK=0", "DARNER_FIRST_START_PRELOAD=0", "DARNER_PROMPTS=playstation", "DARNER_MOUSE_SENS=0.003"]);
        let (s, env) = run_args(Preset::SeriesS, Path::new("g"), &Escolha { prompts: Some("keys"), mouse_sens: None });
        assert_eq!(s[3], "series-s");
        assert_eq!(env.len(), 2);
    }

    #[test]
    fn detects_new_base_by_its_exe() {
        let d = tempfile::tempdir().unwrap();
        let nova = d.path().join("nova.exe");
        let velha = d.path().join("velha.exe");
        std::fs::write(&nova, b"MZ..no --console (menu)--console series-x--console series-s--unimplemented").unwrap();
        std::fs::write(&velha, b"MZ..play --set NAME=VALUE").unwrap();
        assert!(base_nova(&nova));
        assert!(!base_nova(&velha));
        assert!(!base_nova(&d.path().join("nada.exe")));
    }

    #[test]
    fn darner_has_no_keyboard_icons() {
        let c = Escolha { prompts: Some("keys"), mouse_sens: None };
        let v = sets(&args(Preset::SeriesX, Path::new("g"), &c));
        assert!(!v.iter().any(|s| s.starts_with("DARNER_PROMPTS")));
    }

    #[test]
    fn newest_log_by_name() {
        let d = tempfile::tempdir().unwrap();
        for n in ["darner-play-20261204-100000-1.log", "darner-play-20261205-142454-4584.log", "darner-preload-20261206-1.log"] {
            std::fs::write(d.path().join(n), "x").unwrap();
        }
        assert_eq!(newest_play_log(d.path()), Some(d.path().join("darner-play-20261205-142454-4584.log")));
        assert_eq!(newest_play_log(&d.path().join("nada")), None);
    }

    #[test]
    fn detect_and_version() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("darner-2026.12.04.01");
        std::fs::create_dir_all(&root).unwrap();
        assert!(DarnerInstall::detect_with_home(&root, d.path().into()).is_none());
        std::fs::write(root.join(EXE), "x").unwrap();
        let i = DarnerInstall::detect_with_home(&root, d.path().into()).unwrap();
        assert_eq!(i.version(), "2026.12.04.01");
    }
}
