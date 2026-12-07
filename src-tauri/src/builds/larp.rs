//! larp-amd (iceboerg00/larp-amd): detectar a instalação, ler e gravar a pasta do jogo.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct LarpInstall {
    pub root: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum GameDirError {
    Missing,
    NoGta6Exe,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScarlettResult {
    AlreadyThere,
    Linked,
    Copied,
}

/// Pastas onde o Flamingo procura instalações já existentes.
const SEARCH_ROOTS: &[&str] = &[r"C:\Games\Flamingo\builds"];

impl LarpInstall {
    /// Uma pasta é um larp se tiver `bin\larp.exe` e `bin\launch.ps1`.
    pub fn detect(root: &Path) -> Option<LarpInstall> {
        let bin = root.join("bin");
        (bin.join("larp.exe").is_file() && bin.join("launch.ps1").is_file())
            .then(|| LarpInstall { root: root.to_path_buf() })
    }

    /// O sufixo depois de `larp-amd-` no nome da pasta; senão a primeira linha de BUILD.txt.
    pub fn version(&self) -> String {
        let name = self.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(v) = name.strip_prefix("larp-amd-").filter(|v| !v.is_empty()) {
            return v.to_owned();
        }
        std::fs::read_to_string(self.root.join("BUILD.txt"))
            .ok()
            .and_then(|t| t.lines().next().map(|l| l.trim().to_owned()))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| "?".to_owned())
    }

    /// Primeira linha de `game-dir.txt`, sem BOM nem espaços.
    pub fn game_dir(&self) -> Option<PathBuf> {
        let text = std::fs::read_to_string(self.root.join("game-dir.txt")).ok()?;
        let line = text.trim_start_matches('\u{feff}').lines().next()?.trim();
        (!line.is_empty()).then(|| PathBuf::from(line))
    }

    /// Grava `game-dir.txt` em UTF-8 com BOM, como o `configure.ps1` do larp: o `launch.ps1` roda
    /// no PowerShell 5.1, que sem BOM lê o arquivo em ANSI e estraga caminhos com acento.
    pub fn set_game_dir(&self, dir: &Path) -> io::Result<()> {
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(dir.to_string_lossy().as_bytes());
        std::fs::write(self.root.join("game-dir.txt"), bytes)
    }
}

/// Instalações larp encontradas nas pastas conhecidas, as mais novas (por nome) primeiro.
pub fn find_existing() -> Vec<LarpInstall> {
    find_in(SEARCH_ROOTS.iter().map(Path::new))
}

pub fn find_in<'a>(roots: impl Iterator<Item = &'a Path>) -> Vec<LarpInstall> {
    let mut found: Vec<LarpInstall> = roots
        .filter_map(|r| std::fs::read_dir(r).ok())
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("larp-amd"))
        .filter_map(|e| LarpInstall::detect(&e.path()))
        .collect();
    found.sort_by(|a, b| b.root.cmp(&a.root));
    found
}

pub fn validate_game_dir(dir: &Path) -> Result<(), GameDirError> {
    if !dir.is_dir() {
        return Err(GameDirError::Missing);
    }
    if !dir.join("gta6.exe").is_file() {
        return Err(GameDirError::NoGta6Exe);
    }
    Ok(())
}

/// O larp abre `game_scarlett_master.exe`: cria um hardlink para `gta6.exe` (ou copia, se o
/// hardlink falhar, por exemplo noutro disco).
pub fn ensure_scarlett(dir: &Path) -> io::Result<ScarlettResult> {
    let target = dir.join("game_scarlett_master.exe");
    if target.is_file() {
        return Ok(ScarlettResult::AlreadyThere);
    }
    let source = dir.join("gta6.exe");
    if std::fs::hard_link(&source, &target).is_ok() {
        return Ok(ScarlettResult::Linked);
    }
    std::fs::copy(&source, &target)?;
    Ok(ScarlettResult::Copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_larp(parent: &Path, name: &str) -> PathBuf {
        let root = parent.join(name);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "x").unwrap();
        root
    }

    #[test]
    fn detects_larp_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path(), "larp-amd-4.5.1");
        let l = LarpInstall::detect(&root).unwrap();
        assert_eq!(l.version(), "4.5.1");
    }

    #[test]
    fn rejects_random_folder() {
        let d = tempfile::tempdir().unwrap();
        assert!(LarpInstall::detect(d.path()).is_none());
    }

    #[test]
    fn version_from_build_txt_when_folder_is_generic() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path(), "Larp");
        std::fs::write(root.join("BUILD.txt"), "2026.12.06-amd-4.5.1\nmore\n").unwrap();
        assert_eq!(LarpInstall::detect(&root).unwrap().version(), "2026.12.06-amd-4.5.1");
    }

    #[test]
    fn reads_game_dir_with_bom() {
        let d = tempfile::tempdir().unwrap();
        let root = fake_larp(d.path(), "larp-amd-x");
        std::fs::write(root.join("game-dir.txt"), "\u{feff}C:\\G\\game\r\n").unwrap();
        assert_eq!(LarpInstall::detect(&root).unwrap().game_dir(), Some(PathBuf::from(r"C:\G\game")));
    }

    #[test]
    fn set_game_dir_writes_utf8_bom_for_accents() {
        // O launch.ps1 roda no PowerShell 5.1: sem BOM ele lê em ANSI e "João" vira "JoÃ£o".
        let d = tempfile::tempdir().unwrap();
        let l = LarpInstall::detect(&fake_larp(d.path(), "larp-amd-x")).unwrap();
        l.set_game_dir(Path::new(r"C:\Users\João\Jogos\game")).unwrap();
        let bytes = std::fs::read(l.root.join("game-dir.txt")).unwrap();
        assert!(bytes.starts_with(b"\xEF\xBB\xBF"));
        assert_eq!(l.game_dir(), Some(PathBuf::from(r"C:\Users\João\Jogos\game")));
    }

    #[test]
    fn find_in_lists_newest_first() {
        let d = tempfile::tempdir().unwrap();
        fake_larp(d.path(), "larp-amd-4.3-test1");
        fake_larp(d.path(), "larp-amd-4.5.1");
        std::fs::create_dir_all(d.path().join("other")).unwrap();
        let found = find_in(std::iter::once(d.path()));
        assert_eq!(found.len(), 2);
        assert!(found[0].root.ends_with("larp-amd-4.5.1"));
    }

    #[test]
    fn scarlett_hardlink_created() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("gta6.exe"), "x").unwrap();
        assert_eq!(ensure_scarlett(d.path()).unwrap(), ScarlettResult::Linked);
        assert_eq!(std::fs::read_to_string(d.path().join("game_scarlett_master.exe")).unwrap(), "x");
    }

    #[test]
    fn scarlett_already_there() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("gta6.exe"), "x").unwrap();
        std::fs::write(d.path().join("game_scarlett_master.exe"), "x").unwrap();
        assert_eq!(ensure_scarlett(d.path()).unwrap(), ScarlettResult::AlreadyThere);
    }

    #[test]
    fn invalid_game_dir_without_gta6() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(validate_game_dir(d.path()), Err(GameDirError::NoGta6Exe));
        assert_eq!(validate_game_dir(&d.path().join("nope")), Err(GameDirError::Missing));
    }
}

// ---------------------------------------------------------------------------------------------
// Perfis e níveis -> options.ini e data\7952987A\settings.ini
// ---------------------------------------------------------------------------------------------

use crate::ini::IniFile;
use crate::model::{FpsCap, FsrQuality, Level5, Preset, Resolution, Textures, UserSettings, WindowMode};

/// Correções de estabilidade aplicadas em todos os perfis (placas AMD): o XeSS vem ligado de
/// fábrica e falha nelas, cortando o fps pela metade.
pub const STABILITY_FIXES: &[(&str, &str)] = &[("xess_fg", "off")];

const GRAPHICS_KEYS: &[&str] = &[
    "reflection_quality",
    "volumetrics_quality",
    "water_quality",
    "lighting_quality",
    "particle_quality",
    "global_illumination_quality",
    "tree_quality",
    "decal_quality",
    "mirror_quality",
    "hair_simulation_quality",
];
const SHADOW_KEYS: &[&str] = &[
    "directional_shadow_quality",
    "local_shadow_quality",
    "shadow_soft_shadows",
    "rt_directional_shadows",
    "rt_local_shadows",
];
const SHADOW_EXTRA_KEYS: &[&str] = &["shadow_particle_shadows", "rt_dynamic_shadows", "rt_lod_light_shadows"];

#[derive(Debug, Default, PartialEq)]
pub struct Writes {
    pub options: Vec<(String, String)>,
    pub settings: Vec<(String, String)>,
}

impl Writes {
    pub fn setting(&self, key: &str) -> Option<&str> {
        self.settings.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn option(&self, key: &str) -> Option<&str> {
        self.options.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// O que gravar para um perfil. Função pura: não toca em arquivo.
pub fn plan_writes(preset: Preset, s: &UserSettings) -> Writes {
    let mut w = Writes::default();
    let mut opt = |k: &str, v: &str| w.options.push((k.to_owned(), v.to_owned()));
    for (k, v) in STABILITY_FIXES {
        opt(k, v);
    }
    opt("darner_mouse", "on");
    opt(
        "frame_rate",
        match (preset, s.fps) {
            (Preset::Padrao, FpsCap::F30) => "30",
            (Preset::Padrao, FpsCap::F40) => "40",
            (Preset::Padrao, FpsCap::F60) => "60",
            _ => "default",
        },
    );

    let mut set = |k: &str, v: &str| w.settings.push((k.to_owned(), v.to_owned()));
    // "Janela" = como testamos (o jogo decide); só "Tela cheia" liga o modo sem borda.
    set("borderless", if s.modo == WindowMode::TelaCheia { "on" } else { "default" });

    if preset != Preset::Padrao {
        // Series S / X: o jogo como vem de fábrica, só com conforto (modo) e as correções acima.
        for k in ["resolution", "upscaler_mode", "frame_generation", "antilag2", "texture_detail"] {
            set(k, "default");
        }
        for k in GRAPHICS_KEYS.iter().chain(SHADOW_KEYS).chain(SHADOW_EXTRA_KEYS) {
            set(k, "default");
        }
        for k in ["lod_scale", "grass_lod", "small_cull_threshold"] {
            set(k, "default");
        }
        return w;
    }

    set(
        "resolution",
        match s.resolucao {
            Resolution::P720 => "1280x720",
            Resolution::P936 => "1664x936",
            Resolution::P1080 => "1920x1080",
            Resolution::P1440 => "2560x1440",
        },
    );
    set(
        "upscaler_mode",
        match s.fsr {
            FsrQuality::Automatico => "default",
            FsrQuality::DesempenhoMaximo => "ultra performance",
            FsrQuality::Desempenho => "performance",
            FsrQuality::Equilibrado => "balanced",
            FsrQuality::Qualidade => "quality",
        },
    );
    set("frame_generation", if s.geracao_quadros { "2x" } else { "off" });
    set("antilag2", "on");
    set(
        "texture_detail",
        match s.texturas {
            Textures::Alto => "default",
            Textures::Medio => "1 level down",
            Textures::Baixo => "2 levels down",
        },
    );

    let (quality, lod, grass, cull) = match s.graficos {
        Level5::MuitoBaixo => ("low", "0.5", "0.5", "2"),
        Level5::Baixo => ("low", "0.75", "0.75", "default"),
        Level5::Medio => ("default", "default", "default", "default"),
        Level5::Alto => ("high", "1.5", "1", "default"),
        Level5::MuitoAlto => ("ultra", "2", "1.5", "default"),
    };
    for k in GRAPHICS_KEYS {
        set(k, quality);
    }
    set("lod_scale", lod);
    set("grass_lod", grass);
    set("small_cull_threshold", cull);

    let shadow = match s.sombras {
        Level5::MuitoBaixo | Level5::Baixo => "low",
        Level5::Medio => "default",
        Level5::Alto => "high",
        Level5::MuitoAlto => "ultra",
    };
    for k in SHADOW_KEYS {
        set(k, shadow);
    }
    let extra = if s.sombras == Level5::MuitoBaixo { "off" } else { "default" };
    for k in SHADOW_EXTRA_KEYS {
        set(k, extra);
    }
    w
}

impl LarpInstall {
    pub fn options_path(&self) -> PathBuf {
        self.root.join("options.ini")
    }
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("data").join("7952987A").join("settings.ini")
    }

    /// Grava o perfil. Antes da primeira gravação guarda `*.flamingo-backup` (uma vez só).
    pub fn apply(&self, preset: Preset, s: &UserSettings) -> io::Result<()> {
        let w = plan_writes(preset, s);
        write_with_backup(&self.options_path(), &w.options)?;
        write_with_backup(&self.settings_path(), &w.settings)
    }
}

pub(crate) fn write_with_backup(path: &Path, pairs: &[(String, String)]) -> io::Result<()> {
    let mut file = if path.is_file() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".flamingo-backup");
        let backup = PathBuf::from(backup);
        if !backup.exists() {
            std::fs::copy(path, &backup)?;
        }
        IniFile::load(path)?
    } else {
        // Primeira partida de uma build nova: o jogo ainda não criou o settings.ini.
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        IniFile::parse("")
    };
    for (k, v) in pairs {
        file.set(k, v);
    }
    file.save(path)
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    fn padrao() -> Writes {
        plan_writes(Preset::Padrao, &UserSettings::nosso_melhor_larp())
    }

    #[test]
    fn padrao_matches_tested_files() {
        let w = padrao();
        assert_eq!(w.setting("resolution"), Some("1664x936"));
        assert_eq!(w.setting("frame_generation"), Some("2x"));
        assert_eq!(w.setting("antilag2"), Some("on"));
        assert_eq!(w.setting("upscaler_mode"), Some("default"));
        assert_eq!(w.setting("texture_detail"), Some("default"));
        assert_eq!(w.setting("borderless"), Some("default"));
        for k in GRAPHICS_KEYS.iter().chain(SHADOW_KEYS).chain(SHADOW_EXTRA_KEYS) {
            assert_eq!(w.setting(k), Some("default"), "{k}");
        }
        for k in ["lod_scale", "grass_lod", "small_cull_threshold"] {
            assert_eq!(w.setting(k), Some("default"), "{k}");
        }
        assert_eq!(w.option("frame_rate"), Some("30"));
        assert_eq!(w.option("xess_fg"), Some("off"));
        assert_eq!(w.option("darner_mouse"), Some("on"));
    }

    #[test]
    fn series_s_is_factory_but_keeps_fixes() {
        let w = plan_writes(Preset::SeriesS, &UserSettings::nosso_melhor_larp());
        assert_eq!(w.option("frame_rate"), Some("default"));
        assert_eq!(w.option("xess_fg"), Some("off"));
        assert_eq!(w.setting("resolution"), Some("default"));
        assert_eq!(w.setting("frame_generation"), Some("default"));
        assert_eq!(w.setting("upscaler_mode"), Some("default"));
        assert_eq!(w.setting("antilag2"), Some("default"));
        assert_eq!(w.setting("borderless"), Some("default"));
    }

    #[test]
    fn muito_baixo_graphics() {
        let s = UserSettings { graficos: Level5::MuitoBaixo, ..UserSettings::nosso_melhor_larp() };
        let w = plan_writes(Preset::Padrao, &s);
        assert_eq!(w.setting("lod_scale"), Some("0.5"));
        assert_eq!(w.setting("grass_lod"), Some("0.5"));
        assert_eq!(w.setting("small_cull_threshold"), Some("2"));
        assert_eq!(w.setting("mirror_quality"), Some("low"));
    }

    #[test]
    fn muito_alto_shadows_and_other_levels() {
        let s = UserSettings {
            sombras: Level5::MuitoBaixo,
            graficos: Level5::MuitoAlto,
            texturas: Textures::Baixo,
            resolucao: Resolution::P1440,
            fsr: FsrQuality::Qualidade,
            fps: FpsCap::F60,
            geracao_quadros: false,
            modo: WindowMode::TelaCheia,
            ..UserSettings::nosso_melhor_larp()
        };
        let w = plan_writes(Preset::Padrao, &s);
        assert_eq!(w.setting("directional_shadow_quality"), Some("low"));
        assert_eq!(w.setting("rt_dynamic_shadows"), Some("off"));
        assert_eq!(w.setting("water_quality"), Some("ultra"));
        assert_eq!(w.setting("lod_scale"), Some("2"));
        assert_eq!(w.setting("texture_detail"), Some("2 levels down"));
        assert_eq!(w.setting("resolution"), Some("2560x1440"));
        assert_eq!(w.setting("upscaler_mode"), Some("quality"));
        assert_eq!(w.setting("frame_generation"), Some("off"));
        assert_eq!(w.setting("borderless"), Some("on"));
        assert_eq!(w.option("frame_rate"), Some("60"));
    }

    #[test]
    fn apply_backs_up_once() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("data").join("7952987A")).unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "x").unwrap();
        std::fs::write(root.join("options.ini"), "; c\r\nframe_rate = default\r\nxess_fg = 2\r\n").unwrap();
        std::fs::write(root.join("data/7952987A/settings.ini"), "resolution = default\n").unwrap();
        let l = LarpInstall::detect(&root).unwrap();
        l.apply(Preset::Padrao, &UserSettings::nosso_melhor_larp()).unwrap();
        l.apply(Preset::SeriesX, &UserSettings::nosso_melhor_larp()).unwrap();
        let backup = std::fs::read_to_string(root.join("options.ini.flamingo-backup")).unwrap();
        assert_eq!(backup, "; c\r\nframe_rate = default\r\nxess_fg = 2\r\n");
        let opts = IniFile::load(&l.options_path()).unwrap();
        assert_eq!(opts.get("xess_fg").as_deref(), Some("off"));
        let set = IniFile::load(&l.settings_path()).unwrap();
        assert_eq!(set.get("resolution").as_deref(), Some("default"));
        assert!(root.join("data/7952987A/settings.ini.flamingo-backup").exists());
    }

    #[test]
    fn apply_creates_missing_settings_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-new");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "x").unwrap();
        std::fs::write(root.join("options.ini"), "frame_rate = default\n").unwrap();
        let l = LarpInstall::detect(&root).unwrap();
        l.apply(Preset::Padrao, &UserSettings::nosso_melhor_larp()).unwrap();
        let set = IniFile::load(&l.settings_path()).unwrap();
        assert_eq!(set.get("resolution").as_deref(), Some("1664x936"));
    }
}
