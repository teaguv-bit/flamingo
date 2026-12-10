//! Saves: backup e restauração com um clique. Tudo fica neste PC (`%LOCALAPPDATA%\Flamingo\backups`);
//! nada daqui vai para o repositório, para o exe ou para outra pessoa.

use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};

/// O "save de teste do cais" do dono (só existe no PC dele).

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackupInfo {
    /// Nome da pasta (`AAAA-MM-DD_HH-MM-SS`, hora UTC; a tela mostra na hora local).
    pub nome: String,
    pub segundos: u64,
}

/// `AAAA-MM-DD_HH-MM-SS` (UTC) para um instante em segundos desde 1970.
pub fn stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Dias desde 1970 -> data civil (algoritmo de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(false)
}

/// Copia a pasta de saves para `<backups>/<id>/<stamp>` (com `-2`, `-3`… se já existir).
/// Sem saves ainda: erro `NotFound`.
pub fn backup(saves: &Path, backups: &Path, id: &str, now: u64) -> io::Result<PathBuf> {
    if !has_files(saves) {
        return Err(io::Error::new(io::ErrorKind::NotFound, "Ainda não há saves nessa build."));
    }
    let base = backups.join(id).join(stamp(now));
    let mut dest = base.clone();
    let mut n = 2;
    while dest.exists() {
        let mut name = base.as_os_str().to_owned();
        name.push(format!("-{n}"));
        dest = PathBuf::from(name);
        n += 1;
    }
    if let Err(e) = crate::install::copy_dir(saves, &dest) {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(dest)
}

/// Backups dessa build, o mais novo primeiro.
pub fn list_backups(backups: &Path, id: &str) -> Vec<BackupInfo> {
    let Ok(dir) = std::fs::read_dir(backups.join(id)) else { return vec![] };
    let mut list: Vec<BackupInfo> = dir
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| BackupInfo {
            nome: e.file_name().to_string_lossy().into_owned(),
            segundos: e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs()),
        })
        .collect();
    list.sort_by(|a, b| b.nome.cmp(&a.nome));
    list
}

/// Põe `new` no lugar de `saves`: a pasta atual é afastada (não apagada) antes, e volta se a troca
/// falhar. Renomear logo depois de copiar falha às vezes no Windows (antivírus): tenta de novo.
pub fn swap_in(new: &Path, saves: &Path, rename: &dyn Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let retry = |a: &Path, b: &Path| {
        let mut last = Ok(());
        for i in 0..5 {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            last = rename(a, b);
            if last.is_ok() {
                break;
            }
        }
        last
    };
    let mut old = saves.as_os_str().to_owned();
    old.push(".flamingo-old");
    let old = PathBuf::from(old);
    if old.exists() {
        std::fs::remove_dir_all(&old)?;
    }
    let moved = saves.exists();
    if moved {
        retry(saves, &old)?;
    } else if let Some(parent) = saves.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Err(e) = retry(new, saves) {
        if moved {
            let _ = retry(&old, saves);
        }
        return Err(e);
    }
    if moved {
        let _ = std::fs::remove_dir_all(&old);
    }
    Ok(())
}

/// O arquivo mais recente da pasta (subpastas incluídas). Sem arquivos: None.
pub fn newest(dir: &Path) -> Option<std::time::SystemTime> {
    let mut best = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let m = if t.is_dir() { newest(&e.path()) } else { e.metadata().and_then(|m| m.modified()).ok() };
        if m > best {
            best = m;
        }
    }
    best
}

/// Troca os saves pelos de `from` (um backup ou o save de teste). Antes guarda os atuais num
/// backup automático, que é devolvido (None se ainda não havia saves).
pub fn restore(from: &Path, saves: &Path, backups: &Path, id: &str, now: u64) -> io::Result<Option<PathBuf>> {
    if !from.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "Esse backup não existe mais."));
    }
    let auto = if has_files(saves) { Some(backup(saves, backups, id, now)?) } else { None };
    // Copia ao lado e só então troca: se a cópia falhar, os saves atuais continuam lá.
    let mut tmp = saves.as_os_str().to_owned();
    tmp.push(".flamingo-tmp");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    if let Err(e) = crate::install::copy_dir(from, &tmp) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if let Err(e) = swap_in(&tmp, saves, &|a, b| std::fs::rename(a, b)) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(auto)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saves_with(dir: &Path, name: &str, body: &str) -> PathBuf {
        let s = dir.join("saves");
        std::fs::create_dir_all(s.join("0009000000000001")).unwrap();
        std::fs::write(s.join("0009000000000001").join(name), body).unwrap();
        s
    }

    /// Regra do dono: "não quero que os meus saves vão pro meu amigo". Nada de saves no projeto
    /// (que vira o exe e é o que se compartilha).
    #[test]
    fn project_contains_no_saves() {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if ["target", "node_modules", ".git", ".superpowers", "dist"].contains(&name.as_str()) {
                    continue;
                }
                if name == "saves" || name.starts_with("sarc") || name == "0009000000000001" || name.contains("dia-no-cais") {
                    found.push(e.path());
                }
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&e.path(), found);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut found = vec![];
        walk(root, &mut found);
        assert!(found.is_empty(), "{found:?}");
    }

    fn tree(dir: &Path, body: &str) {
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/S"), body).unwrap();
    }

    #[test]
    fn swap_failure_puts_old_saves_back() {
        let d = tempfile::tempdir().unwrap();
        let (new, saves) = (d.path().join("new"), d.path().join("saves"));
        tree(&new, "novo");
        tree(&saves, "atual");
        // O antivírus segura a pasta nova: renomear ela para "saves" sempre falha.
        let rename = |a: &Path, b: &Path| {
            if a == new.as_path() { Err(io::Error::from(io::ErrorKind::PermissionDenied)) } else { std::fs::rename(a, b) }
        };
        assert!(swap_in(&new, &saves, &rename).is_err());
        assert_eq!(std::fs::read_to_string(saves.join("p/S")).unwrap(), "atual");
    }

    #[test]
    fn swap_retries_a_busy_rename() {
        let d = tempfile::tempdir().unwrap();
        let (new, saves) = (d.path().join("new"), d.path().join("saves"));
        tree(&new, "novo");
        tree(&saves, "atual");
        let falhas = std::cell::Cell::new(2);
        let rename = |a: &Path, b: &Path| {
            if a == new.as_path() && falhas.get() > 0 {
                falhas.set(falhas.get() - 1);
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            std::fs::rename(a, b)
        };
        swap_in(&new, &saves, &rename).unwrap();
        assert_eq!(std::fs::read_to_string(saves.join("p/S")).unwrap(), "novo");
        assert!(!new.exists());
        assert!(!d.path().join("saves.flamingo-old").exists());
    }

    #[test]
    fn stamp_is_utc_civil() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        assert_eq!(stamp(1_796_666_400), "2026-12-07_18-00-00");
    }

    #[test]
    fn backup_copies_and_avoids_collision() {
        let d = tempfile::tempdir().unwrap();
        let s = saves_with(d.path(), "SARC0", "v1");
        let b = d.path().join("backups");
        let first = backup(&s, &b, "larp-amd", 0).unwrap();
        let second = backup(&s, &b, "larp-amd", 0).unwrap();
        assert_eq!(first, b.join("larp-amd").join("1970-01-01_00-00-00"));
        assert_eq!(second, b.join("larp-amd").join("1970-01-01_00-00-00-2"));
        assert_eq!(std::fs::read_to_string(second.join("0009000000000001/SARC0")).unwrap(), "v1");
        let list = list_backups(&b, "larp-amd");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].nome, "1970-01-01_00-00-00-2");
    }

    #[test]
    fn backup_without_saves_is_not_found() {
        let d = tempfile::tempdir().unwrap();
        let e = backup(&d.path().join("nada"), &d.path().join("b"), "x", 0).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert!(list_backups(&d.path().join("b"), "x").is_empty());
    }

    #[test]
    fn restore_keeps_automatic_backup_of_current() {
        let d = tempfile::tempdir().unwrap();
        let s = saves_with(d.path(), "SARC0", "atual");
        let b = d.path().join("backups");
        let old = d.path().join("velho");
        std::fs::create_dir_all(old.join("0009000000000001")).unwrap();
        std::fs::write(old.join("0009000000000001/SARC9"), "velho").unwrap();
        let auto = restore(&old, &s, &b, "larp-amd", 60).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(auto.join("0009000000000001/SARC0")).unwrap(), "atual");
        assert_eq!(std::fs::read_to_string(s.join("0009000000000001/SARC9")).unwrap(), "velho");
        assert!(!s.join("0009000000000001/SARC0").exists());
        assert!(old.join("0009000000000001/SARC9").is_file(), "a origem não muda");
    }

    #[test]
    fn restore_into_never_played_build() {
        let d = tempfile::tempdir().unwrap();
        let from = d.path().join("cais");
        std::fs::create_dir_all(from.join("0009000000000001")).unwrap();
        std::fs::write(from.join("0009000000000001/S"), "cais").unwrap();
        let saves = d.path().join("build/data/7952987A/saves");
        assert_eq!(restore(&from, &saves, &d.path().join("b"), "darner", 1).unwrap(), None);
        assert_eq!(std::fs::read_to_string(saves.join("0009000000000001/S")).unwrap(), "cais");
    }

    #[test]
    fn restore_from_missing_source_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let s = saves_with(d.path(), "SARC0", "atual");
        assert!(restore(&d.path().join("sumiu"), &s, &d.path().join("b"), "x", 1).is_err());
        assert_eq!(std::fs::read_to_string(s.join("0009000000000001/SARC0")).unwrap(), "atual");
    }
}
