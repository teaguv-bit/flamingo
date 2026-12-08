//! Iniciar o jogo (via o script da build) e recusar se ele já estiver aberto.

use crate::builds::{Install, LaunchSpec};
use crate::model::{Preset, UserSettings};
use std::path::{Path, PathBuf};
use std::process::Child;

/// Processos de jogo de qualquer build: se algum existir, nada é gravado nem iniciado.
pub const GAME_PROCESSES: &[&str] =
    &["larp.exe", "victory.exe", "darner.exe", "gta6.exe", "ReVictory-RDNA3.exe", "victory-amd.exe"];

#[derive(Debug)]
pub enum PlayError {
    JaAberto,
    PastaInvalida,
    Io(std::io::Error),
}

impl std::fmt::Display for PlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlayError::JaAberto => write!(f, "O jogo já está aberto."),
            PlayError::PastaInvalida => {
                write!(f, "Pasta do jogo inválida: não encontrei o gta6.exe. Escolha a pasta de novo.")
            }
            PlayError::Io(e) => write!(f, "Não foi possível iniciar o jogo: {e}"),
        }
    }
}

/// `powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File <root>\bin\launch.ps1 [-SeriesS]`.
/// Padrão e Series S usam o perfil Series S; Series X vai sem a flag.
pub fn launch_command(root: &Path, preset: Preset) -> (PathBuf, Vec<String>) {
    let script = root.join("bin").join("launch.ps1");
    let mut args: Vec<String> = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"]
        .map(String::from)
        .into();
    args.push(script.to_string_lossy().into_owned());
    if preset != Preset::SeriesX {
        args.push("-SeriesS".into());
    }
    (system_path("powershell.exe"), args)
}

/// Algum processo de jogo aberto? (Lista do próprio Windows: instantânea, sem abrir janela.)
pub fn game_running() -> bool {
    process_names().is_some_and(has_game)
}

/// Para atualizar: na dúvida (lista de processos falhou), considera o jogo aberto.
pub fn game_running_or_unknown() -> bool {
    process_names().is_none_or(has_game)
}

/// Nomes dos executáveis em execução (None: o Windows não deu a lista).
#[cfg(windows)]
pub fn process_names() -> Option<Vec<String>> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    // SAFETY: snapshot e entrada usados só aqui; a entrada vai zerada com dwSize, como a API pede.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut nomes = Vec::new();
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            nomes.push(String::from_utf16_lossy(&e.szExeFile[..n]));
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        (!nomes.is_empty()).then_some(nomes)
    }
}

#[cfg(not(windows))]
pub fn process_names() -> Option<Vec<String>> {
    None
}

/// Programa do Windows pelo caminho completo (System32): um `tasklist.exe` ou `powershell.exe`
/// largado na pasta do Flamingo nunca roda no lugar do verdadeiro. Nunca abre janela de console.
pub fn system_cmd(name: &str) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(system_path(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

pub fn system_path(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let base = Path::new(&root);
    match name {
        "powershell.exe" => base.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe"),
        "explorer.exe" => base.join("explorer.exe"),
        other => base.join("System32").join(format!("{}.exe", other.trim_end_matches(".exe"))),
    }
}

pub fn has_game(nomes: impl IntoIterator<Item = String>) -> bool {
    nomes.into_iter().any(|n| GAME_PROCESSES.iter().any(|g| n.eq_ignore_ascii_case(g)))
}

/// Recusa se o jogo estiver aberto (sem gravar nada); senão grava o perfil e inicia.
pub fn play(
    install: &Install,
    preset: Preset,
    settings: &UserSettings,
    game: Option<&Path>,
    controles: &crate::controller::Escolha,
    running: &dyn Fn() -> bool,
) -> Result<(Child, Option<PathBuf>), PlayError> {
    if running() {
        return Err(PlayError::JaAberto);
    }
    // A pasta pode ter mudado desde a configuração (jogo movido ou reinstalado).
    let game = game.ok_or(PlayError::PastaInvalida)?;
    crate::builds::larp::validate_game_dir(game).map_err(|_| PlayError::PastaInvalida)?;
    crate::builds::larp::ensure_scarlett(game).map_err(PlayError::Io)?;
    let spec = install.prepare(preset, settings, game, controles).map_err(PlayError::Io)?;
    spawn(&spec).map(|c| (c, spec.log.clone())).map_err(PlayError::Io)
}

/// Inicia sem janela. Com `log`, a saída vai para o arquivo (recriado a cada partida); sem, o
/// stderr fica disponível para mostrar o erro (o `throw` do launch.ps1).
pub fn spawn(spec: &LaunchSpec) -> std::io::Result<Child> {
    let mut cmd = std::process::Command::new(&spec.exe);
    cmd.args(&spec.args).current_dir(&spec.cwd);
    // Sobras de testes no Windows (ex.: LARP_PRELOAD=1) não podem mudar o jogo.
    for k in vars_to_clear(std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()), &spec.env) {
        cmd.env_remove(k);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    match &spec.log {
        Some(path) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let out = std::fs::File::create(path)?;
            cmd.stdout(out.try_clone()?).stderr(out);
        }
        None => {
            cmd.stderr(std::process::Stdio::piped());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

/// Variáveis `LARP_*` herdadas do Windows que devem sair antes de iniciar uma build chamada direto
/// (as que o Flamingo passa em `spec_env`). O launch.ps1 do larp já faz isso sozinho.
pub fn vars_to_clear(inherited: impl Iterator<Item = String>, spec_env: &[(String, std::ffi::OsString)]) -> Vec<String> {
    if spec_env.is_empty() {
        return vec![];
    }
    inherited.filter(|k| k.to_ascii_uppercase().starts_with("LARP_")).collect()
}

/// O motivo, no log da build, de o jogo ter fechado logo: a última linha com "error", senão a
/// última linha (sem as cores ANSI).
pub fn error_from_log(log: &str) -> Option<String> {
    let clean = |l: &str| {
        let mut out = String::new();
        let mut chars = l.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '' {
                // ESC [ ... letra
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() && n != '[' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out.trim().to_owned()
    };
    let lines: Vec<String> = log.lines().map(clean).filter(|l| !l.is_empty()).collect();
    lines
        .iter()
        .rev()
        .find(|l| l.to_ascii_lowercase().contains("error"))
        .or_else(|| lines.last())
        .cloned()
}

/// A primeira linha útil do erro do PowerShell (o texto do `throw` do launch.ps1).
pub fn error_message(stderr: &str) -> Option<String> {
    stderr.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_message_is_the_throw_text() {
        let err = "no game at C:\\Jogos\\game: run configure.cmd first\r\nNo C:\\B\\bin\\launch.ps1:20 caractere:5\r\n+     throw \"no game at $gameDir\"\r\n";
        assert_eq!(error_message(err).as_deref(), Some(r"no game at C:\Jogos\game: run configure.cmd first"));
        assert_eq!(error_message("\r\n  \r\n"), None);
    }

    #[test]
    fn inherited_larp_vars_are_removed_for_direct_builds() {
        let inherited = ["PATH", "LARP_PRELOAD", "larp_frame_rate", "LOCALAPPDATA"].map(String::from);
        let spec_env = vec![("LARP_DATA_DIR".to_string(), std::ffi::OsString::from("d"))];
        assert_eq!(vars_to_clear(inherited.iter().cloned(), &spec_env), ["LARP_PRELOAD", "larp_frame_rate"]);
        // larp-amd (launch.ps1 limpa sozinho): nada é mexido
        assert!(vars_to_clear(inherited.iter().cloned(), &[]).is_empty());
    }

    #[test]
    fn error_from_log_prefers_error_lines() {
        let log = "\x1b[2m2026\x1b[0m INFO larp: start\r\n\x1b[31mERROR\x1b[0m larp: falta o arquivo amd_fidelityfx_dx12.dll\r\n INFO larp: exit\r\n\r\n";
        assert_eq!(error_from_log(log).as_deref(), Some("ERROR larp: falta o arquivo amd_fidelityfx_dx12.dll"));
        assert_eq!(error_from_log("linha 1\nultima linha\n").as_deref(), Some("ultima linha"));
        assert_eq!(error_from_log("\n \n"), None);
    }

    #[test]
    fn cmd_series_s_has_flag() {
        let (exe, args) = launch_command(Path::new(r"C:\B\larp"), Preset::SeriesS);
        assert!(exe.ends_with(Path::new("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe")), "{exe:?}");
        assert_eq!(
            args,
            ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", r"C:\B\larp\bin\launch.ps1", "-SeriesS"]
        );
        let (_, padrao) = launch_command(Path::new(r"C:\B\larp"), Preset::Padrao);
        assert_eq!(padrao.last().map(String::as_str), Some("-SeriesS"));
    }

    #[test]
    fn cmd_series_x_has_no_flag() {
        let (_, args) = launch_command(Path::new(r"C:\B\larp"), Preset::SeriesX);
        assert_eq!(args.last().map(String::as_str), Some(r"C:\B\larp\bin\launch.ps1"));
    }

    #[test]
    fn detects_game_case_insensitive() {
        let tem = |nomes: &[&str]| has_game(nomes.iter().map(|s| s.to_string()));
        assert!(tem(&["explorer.exe", "Larp.exe"]));
        assert!(!tem(&["explorer.exe", "larp-helper.exe"]));
        assert!(tem(&["ReVictory-RDNA3.exe"]));
    }

    #[test]
    fn lista_de_processos_do_windows_funciona() {
        let nomes = process_names().expect("lista de processos");
        // O próprio teste está rodando: o nome dele aparece na lista.
        let eu = std::env::current_exe().unwrap();
        let eu = eu.file_name().unwrap().to_string_lossy().to_string();
        assert!(nomes.iter().any(|n| n.eq_ignore_ascii_case(&eu)), "{eu} fora de {} processos", nomes.len());
    }

    #[test]
    fn play_refuses_when_game_dir_invalid_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin/launch.ps1"), "x").unwrap();
        std::fs::write(root.join("options.ini"), "xess_fg = 2\n").unwrap();
        let moved = d.path().join("jogo-que-sumiu");
        std::fs::write(root.join("game-dir.txt"), moved.to_string_lossy().as_bytes()).unwrap();
        let l = Install::detect(crate::builds::Kind::Larp, &root).unwrap();
        let r = play(&l, Preset::Padrao, &UserSettings::nosso_melhor_larp(), Some(&moved), &Default::default(), &|| false);
        let err = r.unwrap_err();
        assert!(matches!(err, PlayError::PastaInvalida));
        assert_eq!(err.to_string(), "Pasta do jogo inválida: não encontrei o gta6.exe. Escolha a pasta de novo.");
        assert_eq!(std::fs::read_to_string(root.join("options.ini")).unwrap(), "xess_fg = 2\n");
    }

    #[test]
    fn play_refuses_when_running_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("data/7952987A")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin/launch.ps1"), "x").unwrap();
        std::fs::write(root.join("options.ini"), "xess_fg = 2\n").unwrap();
        std::fs::write(root.join("data/7952987A/settings.ini"), "resolution = default\n").unwrap();
        let l = Install::detect(crate::builds::Kind::Larp, &root).unwrap();
        let r = play(&l, Preset::Padrao, &UserSettings::nosso_melhor_larp(), Some(root.as_path()), &Default::default(), &|| true);
        assert!(matches!(r, Err(PlayError::JaAberto)));
        assert_eq!(std::fs::read_to_string(root.join("options.ini")).unwrap(), "xess_fg = 2\n");
        assert!(!root.join("options.ini.flamingo-backup").exists());
    }
}
