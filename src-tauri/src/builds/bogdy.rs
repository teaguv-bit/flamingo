//! Victory Bogdy (ByBogdy/victory-bogdy), V1.3+: zip com `victory-amd.exe` e `scripts\PLAY_AMD.ps1`.
//! O Flamingo inicia pelo script do autor (ele monta as variáveis `BOGDY_*` e o orçamento de memória
//! da placa). As configurações ficam no menu F1 do jogo; o Flamingo só corrige o `settings.ini` de
//! fábrica na primeira partida.
//! Dados, saves, cache e logs ficam em `%LOCALAPPDATA%\VIctoryBogdy` (os mesmos do launcher dele).

use crate::model::Preset;
use std::io;
use std::path::{Path, PathBuf};

pub const EXE: &str = "victory-amd.exe";

pub const AVISO: &str = "Experimental: o autor testou só numa RX 9060 XT. A primeira partida traduz os shaders (vários minutos com a imagem parada).";

#[derive(Debug, Clone, PartialEq)]
pub struct BogdyInstall {
    pub root: PathBuf,
    /// `%LOCALAPPDATA%\VIctoryBogdy`.
    pub home: PathBuf,
}

pub fn default_home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("VIctoryBogdy")
}

impl BogdyInstall {
    pub fn detect(root: &Path) -> Option<BogdyInstall> {
        Self::detect_with_home(root, default_home())
    }

    pub fn detect_with_home(root: &Path, home: PathBuf) -> Option<BogdyInstall> {
        (root.join(EXE).is_file() && script(root).is_file()).then(|| BogdyInstall { root: root.to_path_buf(), home })
    }

    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir().join("7952987A").join("settings.ini")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.home.join("bogdy-cache")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.home.join("amd-preload-v1").join("logs")
    }

    /// O log da última partida: `<data>-<id>-runtime.log` (o nome começa pela data, então o maior é o mais novo).
    pub fn newest_log(&self) -> Option<PathBuf> {
        std::fs::read_dir(self.logs_dir())
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with("-runtime.log")))
            .max()
    }

    /// "1.3.0" (do FLAMINGO-TAG.txt gravado na instalação), senão o sufixo da pasta `bogdy-`.
    pub fn version(&self) -> String {
        if let Some(tag) = crate::install::installed_tag(&self.root) {
            return crate::github::display_version(&tag);
        }
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        name.strip_prefix("bogdy-").filter(|v| !v.is_empty()).unwrap_or("?").to_owned()
    }

    /// Só na primeira partida (sem settings.ini ainda): começa pelo de fábrica da versão (com os
    /// comentários que o menu do jogo mantém), como o script do autor faria, mais as correções de
    /// [`PRIMEIRA_PARTIDA`]. Depois disso o arquivo é do jogo: o que mudar no menu fica.
    pub fn apply(&self) -> io::Result<()> {
        let path = self.settings_path();
        if path.exists() {
            return Ok(());
        }
        let fabrica = self.root.join("scripts").join("default-settings.ini");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if fabrica.is_file() {
            std::fs::copy(&fabrica, &path)?;
        }
        let pares: Vec<(String, String)> = PRIMEIRA_PARTIDA.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        crate::builds::larp::write_with_backup(&path, &pares)
    }
}

pub fn script(root: &Path) -> PathBuf {
    root.join("scripts").join("PLAY_AMD.ps1")
}

/// `powershell … -File scripts\PLAY_AMD.ps1 -GameDirectory <jogo> -Console series-s|series-x`.
pub fn launch_command(root: &Path, preset: Preset, game: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let console = if preset == Preset::SeriesX { "series-x" } else { "series-s" };
    let mut args: Vec<std::ffi::OsString> =
        ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"].map(Into::into).into();
    args.push(script(root).into_os_string());
    args.push("-GameDirectory".into());
    args.push(game.as_os_str().to_owned());
    args.push("-Console".into());
    args.push(console.into());
    (crate::launch::system_path("powershell.exe"), args)
}

/// O arquivo de fábrica da Bogdy vem com 1440p e FSR 4 com geração 4x, que só as RX 9000 rodam:
/// na primeira partida isso volta ao de fábrica do jogo (o console do botão escolhido). O
/// `picture_mode` do menu passaria por cima do console do botão, então também começa em `default`.
pub const PRIMEIRA_PARTIDA: &[(&str, &str)] = &[
    ("picture_mode", "default"),
    ("resolution", "default"),
    ("frame_rate", "default"),
    ("upscaler", "default"),
    ("fsr_version", "default"),
    ("frame_generation", "default"),
    ("frame_generator", "default"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(d: &Path) -> BogdyInstall {
        let root = d.join("bogdy-1.3.0");
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join(EXE), "x").unwrap();
        std::fs::write(script(&root), "x").unwrap();
        BogdyInstall::detect_with_home(&root, d.join("VIctoryBogdy")).unwrap()
    }

    #[test]
    fn detect_needs_exe_and_script() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("b");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(EXE), "x").unwrap();
        assert!(BogdyInstall::detect_with_home(&root, d.path().join("h")).is_none());
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(script(&root), "x").unwrap();
        assert!(BogdyInstall::detect_with_home(&root, d.path().join("h")).is_some());
    }

    #[test]
    fn version_from_tag_or_folder() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path());
        assert_eq!(b.version(), "1.3.0");
        std::fs::write(b.root.join("FLAMINGO-TAG.txt"), "v1.4.0").unwrap();
        assert_eq!(b.version(), "1.4.0");
    }

    #[test]
    fn first_start_undoes_the_factory_fsr4_then_the_menu_rules() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path());
        std::fs::write(
            b.root.join("scripts/default-settings.ini"),
            "; comentario\n[picture]\nresolution = 2560x1440\nfsr_version = 4\nframe_generation = 4x\nexposure = 0.0\n",
        )
        .unwrap();
        b.apply().unwrap();
        let ini = std::fs::read_to_string(b.settings_path()).unwrap();
        assert!(ini.contains("; comentario"), "{ini}");
        assert!(ini.contains("exposure = 0.0"), "{ini}");
        for k in ["resolution", "fsr_version", "frame_generation", "picture_mode"] {
            assert!(ini.contains(&format!("{k} = default")), "{k}: {ini}");
        }
        // Depois o arquivo é do jogo: o que o menu gravou fica.
        let menu = "frame_generation = 2x\nexposure = 1.5\n";
        std::fs::write(b.settings_path(), menu).unwrap();
        b.apply().unwrap();
        assert_eq!(std::fs::read_to_string(b.settings_path()).unwrap(), menu);
    }

    #[test]
    fn launch_goes_through_the_authors_script() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path());
        let (exe, args) = launch_command(&b.root, Preset::SeriesX, Path::new(r"C:\Jogo GTA"));
        assert!(exe.ends_with("powershell.exe"));
        let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let i = args.iter().position(|a| a == "-File").unwrap();
        assert_eq!(PathBuf::from(&args[i + 1]), script(&b.root));
        assert_eq!(&args[i + 2..], ["-GameDirectory", r"C:\Jogo GTA", "-Console", "series-x"]);
        let (_, s) = launch_command(&b.root, Preset::SeriesS, Path::new("g"));
        assert_eq!(s.last().unwrap(), "series-s");
    }

    #[test]
    fn newest_runtime_log() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path());
        assert_eq!(b.newest_log(), None);
        std::fs::create_dir_all(b.logs_dir()).unwrap();
        for n in ["20261207-100000-000-aaaa-runtime.log", "20261208-090000-000-bbbb-runtime.log", "20261209-prepare.log"] {
            std::fs::write(b.logs_dir().join(n), "x").unwrap();
        }
        std::fs::write(b.logs_dir().join("20261208-090000-000-bbbb-runtime.log.exit.json"), "{}").unwrap();
        assert_eq!(b.newest_log(), Some(b.logs_dir().join("20261208-090000-000-bbbb-runtime.log")));
    }
}
