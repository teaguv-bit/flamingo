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
// options.ini: só as correções que o F10 não mostra. O settings.ini é do jogo (F10): não mexemos.
// ---------------------------------------------------------------------------------------------

use crate::ini::IniFile;

/// Correções de estabilidade (placas AMD): o XeSS vem ligado de fábrica e falha nelas, cortando o
/// fps pela metade.
pub const STABILITY_FIXES: &[(&str, &str)] = &[("xess_fg", "off")];

/// O que vai no options.ini antes de cada partida. O limite de FPS fica com o F10 (`default`).
pub fn plan_options() -> Vec<(String, String)> {
    let mut w: Vec<(String, String)> = STABILITY_FIXES.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    w.push(("darner_mouse".to_owned(), "on".to_owned()));
    w.push(("frame_rate".to_owned(), "default".to_owned()));
    w
}

impl LarpInstall {
    pub fn options_path(&self) -> PathBuf {
        self.root.join("options.ini")
    }

    /// Grava as correções. Antes da primeira gravação guarda `options.ini.flamingo-backup`.
    pub fn apply(&self) -> io::Result<()> {
        write_with_backup(&self.options_path(), &plan_options())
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
        // Primeira partida de uma build nova: o jogo ainda não criou o arquivo.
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
mod options_tests {
    use super::*;

    fn opt<'a>(w: &'a [(String, String)], k: &str) -> Option<&'a str> {
        w.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn only_fixes_and_fps_left_to_f10() {
        let w = plan_options();
        assert_eq!(opt(&w, "xess_fg"), Some("off"));
        assert_eq!(opt(&w, "darner_mouse"), Some("on"));
        assert_eq!(opt(&w, "frame_rate"), Some("default"));
        assert_eq!(w.len(), 3);
    }

    #[test]
    fn apply_backs_up_once_and_never_touches_the_f10_settings() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("data").join("7952987A")).unwrap();
        std::fs::write(root.join("bin").join("larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "x").unwrap();
        std::fs::write(root.join("options.ini"), "; c\r\nframe_rate = 30\r\nxess_fg = 2\r\n").unwrap();
        let f10 = "borderless = on\nframe_generation = 2x\n";
        std::fs::write(root.join("data/7952987A/settings.ini"), f10).unwrap();
        let l = LarpInstall::detect(&root).unwrap();
        l.apply().unwrap();
        l.apply().unwrap();
        let backup = std::fs::read_to_string(root.join("options.ini.flamingo-backup")).unwrap();
        assert_eq!(backup, "; c\r\nframe_rate = 30\r\nxess_fg = 2\r\n");
        let opts = IniFile::load(&l.options_path()).unwrap();
        assert_eq!(opts.get("xess_fg").as_deref(), Some("off"));
        assert_eq!(opts.get("frame_rate").as_deref(), Some("default"));
        assert_eq!(std::fs::read_to_string(root.join("data/7952987A/settings.ini")).unwrap(), f10);
        assert!(!root.join("data/7952987A/settings.ini.flamingo-backup").exists());
    }
}
