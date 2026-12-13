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

/// O script que abre o jogo: `bin\launch.ps1`, ou `bin\launch2.ps1` (larp-amd 4.7 em diante).
pub fn launch_script(root: &Path) -> PathBuf {
    let bin = root.join("bin");
    let antigo = bin.join("launch.ps1");
    let novo = bin.join("launch2.ps1");
    if !antigo.is_file() && novo.is_file() {
        novo
    } else {
        antigo
    }
}

impl LarpInstall {
    /// Uma pasta é um larp se tiver `bin\larp.exe` e o script de abrir (`launch.ps1` ou `launch2.ps1`).
    pub fn detect(root: &Path) -> Option<LarpInstall> {
        (root.join("bin").join("larp.exe").is_file() && launch_script(root).is_file())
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
    fn detects_larp_amd_47_with_launch2() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-4.7.3");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        assert!(LarpInstall::detect(&root).is_none());
        std::fs::write(root.join("bin/launch2.ps1"), "x").unwrap();
        assert!(LarpInstall::detect(&root).is_some());
        assert_eq!(launch_script(&root), root.join("bin").join("launch2.ps1"));
        let (_, args) = crate::launch::launch_command(&root, crate::model::Preset::SeriesS);
        assert!(args.iter().any(|a| a.ends_with("launch2.ps1")));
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

    /// Ícones dos botões (`auto`, `playstation`, `xbox`, `keys`; None = `auto`). O larp-amd lê `prompts`
    /// do options.ini desde a 4.6; a 4.5.1 recusa chave que não conhece, então nela nada muda.
    pub fn usar_icones_larp(&self, prompts: Option<&str>) -> io::Result<()> {
        let launch = std::fs::read_to_string(launch_script(&self.root))?;
        if !launch.contains("prompts = 'auto'") {
            return Ok(());
        }
        write_with_backup(&self.options_path(), &[("prompts".to_owned(), prompts.unwrap_or("auto").to_owned())])
    }

    /// A CNF fixa `$env:LARP_PROMPTS = 'auto'` no próprio launch.ps1 (e apaga qualquer LARP_ de fora):
    /// o Flamingo troca essa linha pela escolha da tela Controles. Sem a linha, nada muda.
    pub fn usar_icones_cnf(&self, prompts: Option<&str>) -> io::Result<()> {
        let path = launch_script(&self.root);
        let texto = std::fs::read_to_string(&path)?;
        let nova = format!("$env:LARP_PROMPTS = '{}'", prompts.unwrap_or("auto"));
        let mut mudou = false;
        let saida: String = texto
            .split_inclusive('\n')
            .map(|linha| {
                let corpo = linha.trim_end_matches(['\r', '\n']);
                if corpo.trim_start().starts_with("$env:LARP_PROMPTS =") && corpo.trim() != nova {
                    mudou = true;
                    format!("{nova}{}", &linha[corpo.len()..])
                } else {
                    linha.to_owned()
                }
            })
            .collect();
        if mudou {
            std::fs::write(&path, saida)?;
        }
        Ok(())
    }

    /// O arquivo do menu F10 (`data\7952987A\settings.ini`).
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("data").join("7952987A").join("settings.ini")
    }

    /// Guarda de cada jeito de jogar: `settings.ini.perfil-pc` / `settings.ini.perfil-meu`.
    fn perfil_path(&self, pc: bool) -> PathBuf {
        self.settings_path().with_file_name(if pc { "settings.ini.perfil-pc" } else { "settings.ini.perfil-meu" })
    }
    fn marca_path(&self) -> PathBuf {
        self.settings_path().with_file_name("flamingo-perfil.txt")
    }

    /// Antes de abrir a CNF: o `settings.ini` vira o do botão. Botão PC = [`RECOMENDADAS_CNF`] (na
    /// primeira vez); Series S/X = o da pessoa. O que mudar no F10 fica guardado no jeito em que
    /// estava jogando: trocar de botão guarda o atual e põe o outro no lugar.
    pub fn usar_perfil(&self, pc: bool) -> io::Result<()> {
        let live = self.settings_path();
        let marca = self.marca_path();
        let atual_pc = std::fs::read_to_string(&marca).is_ok_and(|t| t.trim() == "pc");
        if atual_pc == pc {
            if pc && !live.is_file() {
                if let Some(dir) = live.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                return std::fs::write(&live, recomendadas());
            }
            return Ok(());
        }
        if let Some(dir) = live.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Guarda o jeito que estava. Sem arquivo (o jogo ainda não gravou): a guarda também some.
        let guarda = self.perfil_path(atual_pc);
        if live.is_file() {
            std::fs::copy(&live, &guarda)?;
        } else if guarda.is_file() {
            std::fs::remove_file(&guarda)?;
        }
        let vez = self.perfil_path(pc);
        if vez.is_file() {
            std::fs::copy(&vez, &live)?;
        } else if pc {
            std::fs::write(&live, recomendadas())?;
        } else if live.is_file() {
            std::fs::remove_file(&live)?;
        }
        std::fs::write(&marca, if pc { "pc" } else { "meu" })
    }
}

/// O `settings.ini` do botão PC na primeira vez (o jogo completa o resto com o padrão dele).
fn recomendadas() -> String {
    RECOMENDADAS_CNF.iter().map(|(k, v)| format!("{k} = {v}\r\n")).collect()
}

/// As do F10 que deixaram a CNF 1.3 melhor numa RX 6600 (8 GB): tela sem borda, geração de quadros
/// 2x pelo FSR, sem TAA e sem motion blur, texturas um nível abaixo (a memória da placa enchia).
/// Os efeitos ficam no padrão do console do botão: baixá-los não deu FPS na cidade.
pub const RECOMENDADAS_CNF: &[(&str, &str)] = &[
    ("borderless", "on"),
    ("frame_generation", "2x"),
    ("frame_generator", "fsr"),
    ("taa", "0"),
    ("motion_blur", "off"),
    ("texture_detail", "1 level down"),
];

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

    #[test]
    fn botao_pc_e_os_do_console_guardam_cada_um_o_seu_f10() {
        let d = tempfile::tempdir().unwrap();
        let l = LarpInstall { root: d.path().to_path_buf() };
        let ler = || std::fs::read_to_string(l.settings_path()).ok();
        let meu = "; f10\nframe_generation = off\nreflection_quality = high\n";
        std::fs::create_dir_all(l.settings_path().parent().unwrap()).unwrap();
        std::fs::write(l.settings_path(), meu).unwrap();
        // Series S/X sem nunca ter usado o PC: nada muda.
        l.usar_perfil(false).unwrap();
        assert_eq!(ler().as_deref(), Some(meu));
        // PC: as recomendadas.
        l.usar_perfil(true).unwrap();
        let pc = ler().unwrap();
        assert!(pc.contains("texture_detail = 1 level down") && pc.contains("frame_generation = 2x"), "{pc}");
        assert!(!pc.contains("reflection_quality"), "{pc}");
        // Ajuste no F10 jogando no PC fica no PC.
        let pc_mexido = format!("{pc}motion_blur = on\r\n");
        std::fs::write(l.settings_path(), &pc_mexido).unwrap();
        l.usar_perfil(true).unwrap();
        assert_eq!(ler().as_deref(), Some(pc_mexido.as_str()));
        // De volta ao console: o da pessoa, intacto.
        l.usar_perfil(false).unwrap();
        assert_eq!(ler().as_deref(), Some(meu));
        // E o PC volta com o ajuste dele.
        l.usar_perfil(true).unwrap();
        assert_eq!(ler().as_deref(), Some(pc_mexido.as_str()));
    }

    #[test]
    fn botao_pc_sem_arquivo_ainda_e_volta_sem_arquivo() {
        let d = tempfile::tempdir().unwrap();
        let l = LarpInstall { root: d.path().to_path_buf() };
        l.usar_perfil(true).unwrap();
        assert!(std::fs::read_to_string(l.settings_path()).unwrap().contains("taa = 0"));
        // A pessoa nunca tinha arquivo: no console volta a não ter (o jogo usa o padrão).
        l.usar_perfil(false).unwrap();
        assert!(!l.settings_path().exists());
    }

    #[test]
    fn cnf_icones_trocam_so_a_linha_do_launch() {
        let d = tempfile::tempdir().unwrap();
        let l = LarpInstall { root: d.path().to_path_buf() };
        std::fs::create_dir_all(d.path().join("bin")).unwrap();
        let launch = d.path().join("bin/launch.ps1");
        let antes = "$env:LARP_DS_TRIGGERS = '1'\r\n$env:LARP_PROMPTS = 'auto'\r\n$env:LARP_TRAINER = '1'\r\n";
        std::fs::write(&launch, antes).unwrap();
        l.usar_icones_cnf(Some("playstation")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&launch).unwrap(),
            "$env:LARP_DS_TRIGGERS = '1'\r\n$env:LARP_PROMPTS = 'playstation'\r\n$env:LARP_TRAINER = '1'\r\n"
        );
        l.usar_icones_cnf(None).unwrap();
        assert_eq!(std::fs::read_to_string(&launch).unwrap(), antes);
        // Versão sem a linha: nada muda.
        std::fs::write(&launch, "x\n").unwrap();
        l.usar_icones_cnf(Some("xbox")).unwrap();
        assert_eq!(std::fs::read_to_string(&launch).unwrap(), "x\n");
    }

    #[test]
    fn larp_icones_so_na_versao_que_conhece_prompts() {
        let d = tempfile::tempdir().unwrap();
        let l = LarpInstall { root: d.path().to_path_buf() };
        std::fs::create_dir_all(d.path().join("bin")).unwrap();
        let launch = d.path().join("bin/launch.ps1");
        // 4.5.1: não conhece `prompts` (e recusaria a chave).
        std::fs::write(&launch, "$opt = @{ frame_rate = 'default' }").unwrap();
        l.usar_icones_larp(Some("playstation")).unwrap();
        assert!(!l.options_path().exists());
        // 4.6+.
        std::fs::write(&launch, "$opt = @{ xess_fg = 'off'; prompts = 'auto' }").unwrap();
        l.usar_icones_larp(Some("playstation")).unwrap();
        assert!(std::fs::read_to_string(l.options_path()).unwrap().contains("prompts = playstation"));
        l.usar_icones_larp(None).unwrap();
        assert!(std::fs::read_to_string(l.options_path()).unwrap().contains("prompts = auto"));
    }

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
