//! Victory Bogdy (ByBogdy/victory-bogdy), V1.3+: zip com `victory-amd.exe` e `scripts\PLAY_AMD.ps1`.
//! O Flamingo inicia pelo script do autor (ele monta as variáveis `BOGDY_*` e o orçamento de memória
//! da placa) e só grava o nosso perfil no `settings.ini` que o menu F1 do jogo também usa.
//! Dados, saves, cache e logs ficam em `%LOCALAPPDATA%\VIctoryBogdy` (os mesmos do launcher dele).

use crate::model::{FpsCap, Preset, UserSettings, WindowMode};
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

    /// Grava o perfil no settings.ini. Sem o arquivo ainda, começa pelo de fábrica da versão (com os
    /// comentários que o menu F1 mantém), como o script do autor faria na primeira partida.
    pub fn apply(&self, preset: Preset, s: &UserSettings) -> io::Result<()> {
        let path = self.settings_path();
        let fabrica = self.root.join("scripts").join("default-settings.ini");
        if !path.exists() && fabrica.is_file() {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::copy(&fabrica, &path)?;
        }
        crate::builds::larp::write_with_backup(&path, &plan_settings(preset, s))
    }
}

pub fn script(root: &Path) -> PathBuf {
    root.join("scripts").join("PLAY_AMD.ps1")
}

/// `powershell … -File scripts\PLAY_AMD.ps1 -GameDirectory <jogo> -Console series-s|series-x`.
/// Padrão e Series S usam o perfil Series S, como nas outras builds.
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

/// O settings.ini da Bogdy tem as chaves gráficas do larp, mais as dele (picture_mode, display_mode,
/// frame_rate, upscaler…). Padrão: o nosso melhor; Series S/X: tudo de fábrica do jogo — inclusive
/// o FSR 4 com geração 4x do arquivo de fábrica da Bogdy, que só as RX 9000 rodam.
pub fn plan_settings(preset: Preset, s: &UserSettings) -> Vec<(String, String)> {
    let larp = crate::builds::larp::plan_writes(preset, s).settings;
    let mut w: Vec<(String, String)> = larp.into_iter().filter(|(k, _)| k != "borderless").collect();
    let mut set = |k: &str, v: &str| w.push((k.to_owned(), v.to_owned()));
    // O console vem do botão escolhido (o picture_mode do F1 passaria por cima dele).
    set("picture_mode", "default");
    set("display_mode", if s.modo == WindowMode::TelaCheia { "borderless" } else { "windowed" });
    if preset != Preset::Padrao {
        for k in ["frame_rate", "upscaler", "fsr_version", "frame_generator"] {
            set(k, "default");
        }
        return w;
    }
    set(
        "frame_rate",
        match s.fps {
            FpsCap::F30 => "30",
            FpsCap::F40 => "40",
            FpsCap::F60 => "60",
        },
    );
    set("upscaler", "fsr");
    // Automático: FSR 4 onde a placa tem, senão 3.1.
    set("fsr_version", "default");
    set("frame_generator", "fsr");
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val<'a>(w: &'a [(String, String)], k: &str) -> Option<&'a str> {
        w.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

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
    fn padrao_is_our_best_with_fsr_auto() {
        let w = plan_settings(Preset::Padrao, &UserSettings::nosso_melhor_larp());
        assert_eq!(val(&w, "resolution"), Some("1664x936"));
        assert_eq!(val(&w, "frame_rate"), Some("30"));
        assert_eq!(val(&w, "frame_generation"), Some("2x"));
        assert_eq!(val(&w, "frame_generator"), Some("fsr"));
        assert_eq!(val(&w, "upscaler"), Some("fsr"));
        assert_eq!(val(&w, "fsr_version"), Some("default"));
        assert_eq!(val(&w, "picture_mode"), Some("default"));
        assert_eq!(val(&w, "display_mode"), Some("windowed"));
        assert_eq!(val(&w, "borderless"), None);
    }

    #[test]
    fn series_x_undoes_the_factory_fsr4() {
        let mut s = UserSettings::nosso_melhor_larp();
        s.modo = WindowMode::TelaCheia;
        let w = plan_settings(Preset::SeriesX, &s);
        for k in ["resolution", "frame_generation", "frame_rate", "upscaler", "fsr_version", "frame_generator"] {
            assert_eq!(val(&w, k), Some("default"), "{k}");
        }
        assert_eq!(val(&w, "display_mode"), Some("borderless"));
    }

    #[test]
    fn apply_starts_from_factory_file_and_keeps_comments() {
        let d = tempfile::tempdir().unwrap();
        let b = fake(d.path());
        std::fs::write(
            b.root.join("scripts/default-settings.ini"),
            "; comentario\n[picture]\nresolution = 2560x1440\nfsr_version = 4\nframe_generation = 4x\nexposure = 0.0\n",
        )
        .unwrap();
        b.apply(Preset::Padrao, &UserSettings::nosso_melhor_larp()).unwrap();
        let ini = std::fs::read_to_string(b.settings_path()).unwrap();
        assert!(ini.contains("; comentario"), "{ini}");
        assert!(ini.contains("resolution = 1664x936"), "{ini}");
        assert!(ini.contains("fsr_version = default"), "{ini}");
        assert!(ini.contains("frame_generation = 2x"), "{ini}");
        assert!(ini.contains("exposure = 0.0"), "{ini}");
        // Já existindo, o de fábrica não volta por cima.
        std::fs::write(b.settings_path(), "exposure = 1.5\n").unwrap();
        b.apply(Preset::Padrao, &UserSettings::nosso_melhor_larp()).unwrap();
        assert!(std::fs::read_to_string(b.settings_path()).unwrap().contains("exposure = 1.5"));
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
        let (_, s) = launch_command(&b.root, Preset::Padrao, Path::new("g"));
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
