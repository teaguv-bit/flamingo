//! "Última sessão": resumo do `logs\play.log` do larp (fps real, fps na tela, tempo, travou?).

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SessionSummary {
    /// Média das linhas `larp_gpu::host: <x> fps … <n> draws/frame` com mais de 1500 draws (no mundo).
    pub fps_real: Option<f32>,
    /// Média de `frame generation: pictures shown <x> a second`.
    pub fps_tela: Option<f32>,
    /// Último menos primeiro horário do log.
    pub minutos: Option<u32>,
    /// `887A0006`, `device removed` ou `host GPU failure` no log.
    pub travou: bool,
}

/// Linhas a partir de onde o jogo está no mundo (e não no menu ou compilando).
const WORLD_DRAWS: u32 = 1500;

pub fn summarize(log: &str) -> SessionSummary {
    let mut real = Vec::new();
    let mut tela = Vec::new();
    let mut first: Option<u64> = None;
    let mut last: Option<u64> = None;
    let mut travou = false;
    for raw in log.lines() {
        let line = strip_ansi(raw);
        if let Some(secs) = seconds_of_day(&line) {
            first.get_or_insert(secs);
            last = Some(secs);
        }
        if line.contains("887A0006") || line.contains("device removed") || line.contains("host GPU failure") {
            travou = true;
        }
        // larp, ReVictory e CNF: larp_gpu; Darner: darner_gpu; Bogdy: bogdy_gpu (mesmo formato).
        let gpu = ["larp_gpu::host: ", "darner_gpu::host: ", "bogdy_gpu::host: "]
            .iter()
            .find_map(|m| line.split(m).nth(1));
        if let Some(rest) = gpu {
            let fps = rest.split(" fps").next().and_then(|v| v.trim().parse::<f32>().ok());
            let draws = rest
                .split(" draws/frame")
                .next()
                .and_then(|v| v.rsplit(' ').next())
                .and_then(|v| v.parse::<u32>().ok());
            if let (Some(fps), Some(d)) = (fps, draws) {
                if d > WORLD_DRAWS {
                    real.push(fps);
                }
            }
        }
        if let Some(rest) = line.split("pictures shown ").nth(1) {
            if let Some(v) = rest.split(' ').next().and_then(|v| v.parse::<f32>().ok()) {
                tela.push(v);
            }
        }
    }
    let avg = |v: &[f32]| (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32);
    SessionSummary {
        fps_real: avg(&real),
        fps_tela: avg(&tela),
        minutos: first.zip(last).map(|(a, b)| (b.saturating_sub(a) / 60) as u32),
        travou,
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // ESC [ ... letra
            for c2 in chars.by_ref() {
                if c2.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `2026-12-07T14:27:43.9Z ...` -> segundos desde 1970 (o log é em UTC: sessões à noite no
/// Brasil passam da meia-noite UTC).
fn seconds_of_day(line: &str) -> Option<u64> {
    if line.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    let num = |a: usize, b: usize| line.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, s) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    // Dias desde 1970-01-01 (algoritmo "days from civil").
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + s).ok()
}

/// Resumos já feitos, por arquivo (tamanho e data dizem se mudou): o log do Darner passa de
/// 40 MB e a tela pede o resumo a cada atualização.
type Chave = (std::path::PathBuf, u64, Option<std::time::SystemTime>);
static RESUMOS: std::sync::Mutex<Vec<(Chave, SessionSummary)>> = std::sync::Mutex::new(Vec::new());

/// Resumo de um log (sem o arquivo: vazio). Só lê de novo se o arquivo mudou.
pub fn summarize_file(path: &Path) -> SessionSummary {
    let Ok(meta) = std::fs::metadata(path) else { return SessionSummary::default() };
    let chave: Chave = (path.to_path_buf(), meta.len(), meta.modified().ok());
    let mut resumos = RESUMOS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, s)) = resumos.iter().find(|(k, _)| *k == chave) {
        return s.clone();
    }
    let s = std::fs::read(path).map(|b| summarize(&String::from_utf8_lossy(&b))).unwrap_or_default();
    resumos.retain(|((p, _, _), _)| p != path);
    resumos.push((chave, s.clone()));
    s
}

/// Lê `logs\play.log` (sessão encerrada) ou `logs\play.log.err` (jogo aberto).
pub fn last_session(root: &Path) -> SessionSummary {
    let logs = root.join("logs");
    ["play.log", "play.log.err"]
        .iter()
        .map(|f| logs.join(f))
        .find(|p| p.is_file())
        .map(|p| summarize_file(&p))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = include_str!("../tests/fixtures/play-real.log");
    const CRASH: &str = include_str!("../tests/fixtures/play-crash.log");

    #[test]
    fn real_log_averages() {
        let s = summarize(REAL);
        let real = s.fps_real.unwrap();
        assert!((18.0..=26.0).contains(&real), "{real}");
        let tela = s.fps_tela.unwrap();
        assert!((30.0..=60.0).contains(&tela), "{tela}");
        assert!(s.minutos.is_some());
        assert!(!s.travou);
    }

    #[test]
    fn resumo_do_arquivo_acompanha_mudancas() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("play.log");
        let linha = |fps: u32| format!("2026-12-05T14:25:01.3Z  INFO darner_gpu::host: {fps}.0 fps, 1 ms/frame (x), 3100 draws/frame\n");
        std::fs::write(&p, linha(20)).unwrap();
        assert_eq!(summarize_file(&p).fps_real, Some(20.0));
        assert_eq!(summarize_file(&p).fps_real, Some(20.0));
        // Sessão nova no mesmo arquivo: o resumo muda junto.
        std::fs::write(&p, linha(40) + &linha(40)).unwrap();
        assert_eq!(summarize_file(&p).fps_real, Some(40.0));
        assert_eq!(summarize_file(&d.path().join("nao-existe.log")), SessionSummary::default());
    }

    #[test]
    fn darner_lines_count() {
        let world = "2026-12-05T14:25:01.3Z  INFO darner_gpu::host: 42.0 fps, 23.8 ms/frame (x), 3100 draws/frame, dropped 0
";
        assert_eq!(summarize(world).fps_real, Some(42.0));
    }

    #[test]
    fn menu_lines_ignored() {
        let menu = "2026-12-07T14:27:43.9Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (x), 11 draws/frame; d\n";
        assert_eq!(summarize(menu).fps_real, None);
    }

    #[test]
    fn crash_detected() {
        assert!(summarize(CRASH).travou);
    }

    #[test]
    fn empty_log() {
        assert_eq!(summarize(""), SessionSummary::default());
    }

    #[test]
    fn minutes_from_timestamps() {
        let log = "2026-12-07T14:00:00.0Z  INFO a\n2026-12-07T14:38:30.0Z  INFO b\n";
        assert_eq!(summarize(log).minutos, Some(38));
    }

    #[test]
    fn minutes_across_utc_midnight() {
        // 20:30-22:00 no Brasil = 23:30-01:00 UTC no log.
        let log = "2026-12-07T23:30:00.0Z  INFO a\n2026-12-08T01:00:00.0Z  INFO b\n";
        assert_eq!(summarize(log).minutos, Some(90));
    }

    #[test]
    fn missing_logs_folder_gives_empty() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(last_session(d.path()), SessionSummary::default());
    }
}
