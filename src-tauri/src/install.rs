//! Instalar e atualizar uma build a partir do zip da release.

use crate::builds::larp::LarpInstall;
use std::io;
use std::path::{Path, PathBuf};

/// Extrai o zip em `dest`. Se tudo estiver dentro de uma única pasta (ex.: `Larp/`), tira essa pasta.
/// Recusa entradas que escapariam de `dest` (`../`).
pub fn extract_zip(zip: &Path, dest: &Path) -> io::Result<()> {
    let bad = |e: zip::result::ZipError| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?).map_err(bad)?;

    // Todos os caminhos, já conferidos (nada de "../" nem caminho absoluto).
    let mut names = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(bad)?;
        let path = entry.enclosed_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("caminho inseguro no zip: {}", entry.name()))
        })?;
        names.push((path, entry.is_dir()));
    }

    // Uma única pasta no topo (ex.: "Larp/")? Então ela é tirada.
    let first = |p: &PathBuf| p.components().next().map(|c| c.as_os_str().to_owned());
    let root = names.first().and_then(|(p, _)| first(p));
    let strip = root.as_ref().is_some_and(|r| {
        names.iter().all(|(p, is_dir)| first(p).as_ref() == Some(r) && (p.components().count() > 1 || *is_dir))
    });

    for (i, (path, is_dir)) in names.iter().enumerate() {
        let rel: PathBuf = if strip { path.components().skip(1).collect() } else { path.clone() };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(&rel);
        if *is_dir {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut entry = archive.by_index(i).map_err(bad)?;
        let mut file = std::fs::File::create(&out)?;
        io::copy(&mut entry, &mut file)?;
    }
    Ok(())
}

/// Gravado pelo Flamingo em toda build que ele instala (builds sem BUILD.txt, como o ReVictory).
pub const TAG_FILE: &str = "FLAMINGO-TAG.txt";

/// A tag: `FLAMINGO-TAG.txt`, senão a registrada em `BUILD.txt` (`... tag v2026.12.06-amd-4.5.1, commit ...`).
pub fn installed_tag(root: &Path) -> Option<String> {
    if let Ok(t) = std::fs::read_to_string(root.join(TAG_FILE)) {
        let t = t.trim();
        if !t.is_empty() {
            return Some(t.to_owned());
        }
    }
    let text = std::fs::read_to_string(root.join("BUILD.txt")).ok()?;
    let after = text.split(" tag ").nth(1)?;
    let tag = after.split([',', ' ', '\n', '\r']).next()?.trim();
    (!tag.is_empty()).then(|| tag.to_owned())
}

/// Pasta final de uma build: `<builds_dir>/<id>-<versão>`.
pub fn target_dir(builds_dir: &Path, id: &str, version: &str) -> PathBuf {
    builds_dir.join(format!("{id}-{version}"))
}

/// Extrai em `<final>.tmp`, confere com `reconhece` e só então renomeia para a pasta final.
pub fn install_zip(zip: &Path, target: &Path, reconhece: &dyn Fn(&Path) -> bool) -> io::Result<()> {
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    if target.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} já existe", target.display())));
    }
    let staged = (|| {
        extract_zip(zip, &tmp)?;
        if !reconhece(&tmp) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "o zip não tem uma build reconhecível"));
        }
        std::fs::rename(&tmp, target)
    })();
    if let Err(e) = staged {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Extrai em `<final>.tmp`, renomeia para a pasta final e grava a pasta do jogo.
pub fn install_larp(zip: &Path, target: &Path, game_dir: Option<&Path>) -> io::Result<LarpInstall> {
    install_zip(zip, target, &|p| LarpInstall::detect(p).is_some())?;
    let install = LarpInstall::detect(target)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "build não encontrada após instalar"))?;
    if let Some(game) = game_dir {
        install.set_game_dir(game)?;
    }
    Ok(install)
}

/// Instala a nova versão e traz da anterior `data\`, `cache\` e `bindings.ini` (saves, configurações
/// e shaders). A pasta antiga fica no disco.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CacheMode {
    /// Build instalada pelo Flamingo: o cache de shaders é movido.
    Move,
    /// Build que já existia no PC (adotada de outra pasta): nada sai de lá, tudo é copiado.
    Copy,
}

pub fn update_larp(
    old: &LarpInstall,
    zip: &Path,
    target: &Path,
    game_dir: Option<&Path>,
    cache: CacheMode,
    recompila: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> io::Result<LarpInstall> {
    let new = install_larp(zip, target, game_dir)?;
    trazer_da_anterior(&old.root, &new.root, cache, recompila, progress)?;
    Ok(new)
}

/// Traz da versão `old` para a `new` (mesmo formato do larp: `data\`, `cache\`, `bindings.ini`).
/// Saves e configurações são COPIADOS: a pasta antiga nunca perde nada. Se a cópia falhar, a
/// pasta nova é apagada e tudo fica como estava. O cache só economiza tempo: se falhar, segue.
pub fn trazer_da_anterior(
    old: &Path,
    new: &Path,
    cache: CacheMode,
    recompila: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> io::Result<()> {
    let essentials = (|| {
        let data = old.join("data");
        if data.is_dir() {
            copy_dir(&data, &new.join("data"))?;
        }
        let bindings = old.join("bindings.ini");
        if bindings.is_file() {
            std::fs::copy(&bindings, new.join("bindings.ini"))?;
        }
        Ok(())
    })();
    if let Err(e) = essentials {
        let _ = std::fs::remove_dir_all(new);
        return Err(e);
    }
    // O cache só economiza tempo: se não der para trazer, o jogo refaz. Quando a release pede
    // para recompilar, shaders e pipelines antigos ficam na pasta antiga.
    let from = old.join("cache");
    if from.is_dir() {
        let to = new.join("cache");
        if let Err(e) = bring_cache(&from, &to, cache, recompila, progress) {
            eprintln!("flamingo: cache não foi trazido ({e})");
        }
    }
    Ok(())
}

/// O que algumas builds não trazem no download: o Direct3D 12 (Agility SDK, em `D3D12\`) e o FSR
/// (em `fsr\`). Se faltarem em `dest`, vêm de outra build já instalada que tenha (primeiro das
/// `preferidas`, depois de qualquer pasta em `builds_dir`). Só copia; a origem não muda.
/// Devolve o que não achou em lugar nenhum (o jogo então avisa ao abrir).
pub fn completar_dependencias(dest: &Path, builds_dir: &Path, preferidas: &[&Path]) -> Vec<&'static str> {
    const DEPS: [(&str, &str); 2] = [("D3D12", "D3D12Core.dll"), ("fsr", "amd_fidelityfx_loader_dx12.dll")];
    let mut raizes: Vec<PathBuf> = preferidas.iter().map(|p| p.to_path_buf()).collect();
    if let Ok(d) = std::fs::read_dir(builds_dir) {
        let mut outras: Vec<PathBuf> = d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        // Das mais novas para as mais antigas (o nome tem a versão): as DLLs mais recentes primeiro.
        outras.sort();
        outras.reverse();
        raizes.extend(outras);
    }
    let mut faltando = Vec::new();
    for (pasta, marca) in DEPS {
        let alvo = dest.join(pasta);
        if alvo.join(marca).is_file() {
            continue;
        }
        let origem = raizes
            .iter()
            .filter(|r| !dest.starts_with(r))
            .flat_map(|r| [r.join("bin").join(pasta), r.join(pasta)])
            .find(|o| o.join(marca).is_file());
        match origem.map(|o| copy_dir(&o, &alvo)) {
            Some(Ok(())) => {}
            Some(Err(e)) => {
                eprintln!("flamingo: não copiei {pasta}: {e}");
                faltando.push(pasta);
            }
            None => faltando.push(pasta),
        }
    }
    faltando
}

/// Leva saves e ajustes da versão `de` para a versão `para` (larp/CNF guardam tudo em `data\`).
/// Os saves que já estavam em `para` vão antes para os backups (aparecem na tela Saves), a não
/// ser que sejam iguais aos que chegam (ir e voltar sem jogar não enche a lista de backups).
/// `de` nunca é alterada.
pub fn trocar_dados(de: &Path, para: &Path, backups: &Path, id: &str, now: u64) -> io::Result<()> {
    let saves = |raiz: &Path| raiz.join("data").join("7952987A").join("saves");
    let saves_para = saves(para);
    if !mesmo_conteudo(&saves(de), &saves_para) {
        match crate::saves::backup(&saves_para, backups, id, now) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let data_de = de.join("data");
    if data_de.is_dir() {
        let data_para = para.join("data");
        if data_para.exists() {
            std::fs::remove_dir_all(&data_para)?;
        }
        copy_dir(&data_de, &data_para)?;
    }
    let bindings = de.join("bindings.ini");
    if bindings.is_file() {
        std::fs::copy(&bindings, para.join("bindings.ini"))?;
    }
    Ok(())
}

/// As duas pastas existem e têm os mesmos arquivos, byte a byte (na dúvida: false).
fn mesmo_conteudo(a: &Path, b: &Path) -> bool {
    fn lista(raiz: &Path, dir: &Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) -> io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            if e.file_type()?.is_dir() {
                lista(raiz, &p, out)?;
            } else {
                out.push((p.strip_prefix(raiz).unwrap_or(&p).to_path_buf(), std::fs::read(&p)?));
            }
        }
        Ok(())
    }
    let ler = |raiz: &Path| -> Option<Vec<_>> {
        let mut v = Vec::new();
        lista(raiz, raiz, &mut v).ok()?;
        v.sort();
        Some(v)
    };
    matches!((ler(a), ler(b)), (Some(x), Some(y)) if x == y)
}

const SHADER_DIRS: [&str; 2] = ["pipelines", "shaders"];

fn bring_cache(
    from: &Path,
    to: &Path,
    mode: CacheMode,
    recompila: bool,
    progress: &mut dyn FnMut(u64, u64),
) -> io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    std::fs::create_dir_all(to)?;
    let mut items = Vec::new();
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if recompila && SHADER_DIRS.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            continue;
        }
        items.push(entry.path());
    }
    let total: u64 = items.iter().map(|p| count_files(p)).sum();
    let mut feito = 0;
    progress(0, total);
    for item in items {
        let dest = to.join(item.file_name().unwrap_or_default());
        if matches!(mode, CacheMode::Move) && std::fs::rename(&item, &dest).is_ok() {
            feito += count_files(&dest);
            progress(feito, total);
            continue;
        }
        if item.is_dir() {
            copy_dir_progress(&item, &dest, &mut |n| {
                feito += n;
                progress(feito, total);
            })?;
        } else {
            std::fs::copy(&item, &dest)?;
            feito += 1;
            progress(feito, total);
        }
        if matches!(mode, CacheMode::Move) {
            if item.is_dir() {
                std::fs::remove_dir_all(&item)?;
            } else {
                std::fs::remove_file(&item)?;
            }
        }
    }
    Ok(())
}

fn count_files(p: &Path) -> u64 {
    if p.is_dir() {
        std::fs::read_dir(p).map(|d| d.flatten().map(|e| count_files(&e.path())).sum()).unwrap_or(0)
    } else {
        1
    }
}

/// Como `copy_dir`, avisando a cada arquivo copiado.
fn copy_dir_progress(from: &Path, to: &Path, done: &mut dyn FnMut(u64)) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_progress(&entry.path(), &dest, done)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
            done(1);
        }
    }
    Ok(())
}

/// Builds de um exe só: põe o exe baixado em `<target>` (via `<target>.tmp`) com o FLAMINGO-TAG.txt.
pub fn install_single_exe(downloaded: &Path, target: &Path, exe_name: &str, tag: &str) -> io::Result<()> {
    if target.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "versão já instalada"));
    }
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    let staged = (|| {
        std::fs::create_dir_all(&tmp)?;
        let exe = tmp.join(exe_name);
        if std::fs::rename(downloaded, &exe).is_err() {
            std::fs::copy(downloaded, &exe)?;
            std::fs::remove_file(downloaded)?;
        }
        std::fs::write(tmp.join(TAG_FILE), tag)?;
        std::fs::rename(&tmp, target)
    })();
    if staged.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    staged
}

/// Move uma pasta; se o rename falhar (outro disco), copia tudo e só então apaga a origem.
pub fn move_dir(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)?;
    std::fs::remove_dir_all(from)
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, entries: &[(&str, &str)]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in entries {
            if name.ends_with('/') {
                z.add_directory(*name, opts).unwrap();
            } else {
                z.start_file(*name, opts).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
        }
        z.finish().unwrap();
    }

    const LARP_FILES: &[(&str, &str)] = &[
        ("bin/larp.exe", "x"),
        ("bin/launch.ps1", "x"),
        ("BUILD.txt", "larp.exe built 2026-12-06 from github.com/iceboerg00/larp-amd, tag v2026.12.06-amd-4.5.1, commit f074d77 (x)\n"),
        ("options.ini", "frame_rate = default\n"),
    ];

    #[test]
    fn flat_and_rooted_zips_give_same_tree() {
        let d = tempfile::tempdir().unwrap();
        let flat = d.path().join("flat.zip");
        make_zip(&flat, LARP_FILES);
        let rooted = d.path().join("rooted.zip");
        let with_root: Vec<(String, &str)> = LARP_FILES.iter().map(|(n, b)| (format!("Larp/{n}"), *b)).collect();
        let refs: Vec<(&str, &str)> = with_root.iter().map(|(n, b)| (n.as_str(), *b)).collect();
        make_zip(&rooted, &refs);
        for (zip, out) in [(&flat, "a"), (&rooted, "b")] {
            extract_zip(zip, &d.path().join(out)).unwrap();
            assert!(d.path().join(out).join("bin/launch.ps1").is_file(), "{out}");
            assert!(d.path().join(out).join("BUILD.txt").is_file(), "{out}");
        }
    }

    #[test]
    fn refuses_path_escape() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("evil.zip");
        make_zip(&z, &[("../evil.txt", "x"), ("ok.txt", "y")]);
        assert!(extract_zip(&z, &d.path().join("out")).is_err());
        assert!(!d.path().join("evil.txt").exists());
    }

    #[test]
    fn reads_installed_tag() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("BUILD.txt"), LARP_FILES[2].1).unwrap();
        assert_eq!(installed_tag(d.path()).as_deref(), Some("v2026.12.06-amd-4.5.1"));
        assert_eq!(installed_tag(&d.path().join("nada")), None);
    }

    #[test]
    fn install_creates_detected_larp_with_game_dir() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("larp.zip");
        make_zip(&z, LARP_FILES);
        let target = target_dir(&d.path().join("builds"), "larp-amd", "4.5.1");
        let game = d.path().join("game");
        let l = install_larp(&z, &target, Some(&game)).unwrap();
        assert_eq!(l.root, target);
        assert_eq!(l.game_dir(), Some(game));
        assert!(!d.path().join("builds/larp-amd-4.5.1.tmp").exists());
    }

    fn pasta_com_save(raiz: &Path, conteudo: &str) {
        std::fs::create_dir_all(raiz.join("data/7952987A/saves")).unwrap();
        std::fs::write(raiz.join("data/7952987A/saves/S0"), conteudo).unwrap();
    }

    #[test]
    fn troca_leva_saves_e_faz_backup() {
        let d = tempfile::tempdir().unwrap();
        let (a, b, backups) = (d.path().join("a"), d.path().join("b"), d.path().join("backups"));
        pasta_com_save(&a, "novo");
        std::fs::write(a.join("bindings.ini"), "teclas").unwrap();
        pasta_com_save(&b, "velho");
        trocar_dados(&a, &b, &backups, "larp-amd", 1_765_000_000).unwrap();
        assert_eq!(std::fs::read_to_string(b.join("data/7952987A/saves/S0")).unwrap(), "novo");
        assert_eq!(std::fs::read_to_string(b.join("bindings.ini")).unwrap(), "teclas");
        assert_eq!(std::fs::read_to_string(a.join("data/7952987A/saves/S0")).unwrap(), "novo");
        let feitos = crate::saves::list_backups(&backups, "larp-amd");
        assert_eq!(feitos.len(), 1);
        let copia = backups.join("larp-amd").join(&feitos[0].nome).join("S0");
        assert_eq!(std::fs::read_to_string(copia).unwrap(), "velho");
    }

    #[test]
    fn troca_com_saves_iguais_nao_cria_backup() {
        let d = tempfile::tempdir().unwrap();
        let (a, b, backups) = (d.path().join("a"), d.path().join("b"), d.path().join("backups"));
        pasta_com_save(&a, "mesmo");
        pasta_com_save(&b, "mesmo");
        // Ir e voltar entre versões sem jogar: nada a perder, nenhum backup repetido.
        trocar_dados(&a, &b, &backups, "larp-amd", 1_765_000_000).unwrap();
        trocar_dados(&b, &a, &backups, "larp-amd", 1_765_000_001).unwrap();
        assert!(crate::saves::list_backups(&backups, "larp-amd").is_empty());
        // Um arquivo a mais no destino já conta como diferente.
        std::fs::write(b.join("data/7952987A/saves/S1"), "extra").unwrap();
        trocar_dados(&a, &b, &backups, "larp-amd", 1_765_000_002).unwrap();
        assert_eq!(crate::saves::list_backups(&backups, "larp-amd").len(), 1);
    }

    #[test]
    fn troca_sem_data_no_destino_nao_cria_backup() {
        let d = tempfile::tempdir().unwrap();
        let (a, b, backups) = (d.path().join("a"), d.path().join("b"), d.path().join("backups"));
        pasta_com_save(&a, "novo");
        std::fs::create_dir_all(&b).unwrap();
        trocar_dados(&a, &b, &backups, "larp-amd", 1_765_000_000).unwrap();
        assert_eq!(std::fs::read_to_string(b.join("data/7952987A/saves/S0")).unwrap(), "novo");
        assert!(!backups.exists());
    }

    #[test]
    fn broken_zip_leaves_no_folder() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("broken.zip");
        std::fs::write(&z, b"PK not really a zip").unwrap();
        let target = target_dir(&d.path().join("builds"), "larp-amd", "9");
        assert!(install_larp(&z, &target, None).is_err());
        assert!(!target.exists());
        assert!(!d.path().join("builds/larp-amd-9.tmp").exists());
    }

    #[test]
    fn update_brings_saves_cache_and_bindings() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("larp.zip");
        make_zip(&z, LARP_FILES);
        let old = install_larp(&z, &d.path().join("old"), None).unwrap();
        std::fs::create_dir_all(old.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(old.root.join("data/7952987A/saves/SARC0000"), "save").unwrap();
        std::fs::create_dir_all(old.root.join("cache")).unwrap();
        std::fs::write(old.root.join("cache/pipelines.bin"), "cache").unwrap();
        std::fs::write(old.root.join("bindings.ini"), "keys").unwrap();
        let new = update_larp(&old, &z, &d.path().join("new"), None, CacheMode::Move, false, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read_to_string(new.root.join("data/7952987A/saves/SARC0000")).unwrap(), "save");
        assert_eq!(std::fs::read_to_string(new.root.join("cache/pipelines.bin")).unwrap(), "cache");
        assert_eq!(std::fs::read_to_string(new.root.join("bindings.ini")).unwrap(), "keys");
    }

    #[test]
    fn update_copies_saves_and_old_keeps_them() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("larp.zip");
        make_zip(&z, LARP_FILES);
        let old = install_larp(&z, &d.path().join("old"), None).unwrap();
        std::fs::create_dir_all(old.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(old.root.join("data/7952987A/saves/S0"), "save").unwrap();
        std::fs::create_dir_all(old.root.join("cache")).unwrap();
        std::fs::write(old.root.join("cache/p.bin"), "c").unwrap();
        let new = update_larp(&old, &z, &d.path().join("new"), None, CacheMode::Copy, false, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read_to_string(new.root.join("data/7952987A/saves/S0")).unwrap(), "save");
        assert_eq!(std::fs::read_to_string(new.root.join("cache/p.bin")).unwrap(), "c");
        // A pasta antiga continua inteira (adotada de outra pasta).
        assert!(old.root.join("data/7952987A/saves/S0").is_file());
        assert!(old.root.join("cache/p.bin").is_file());
    }

    fn old_with_full_cache(d: &Path, z: &Path) -> LarpInstall {
        let old = install_larp(z, &d.join("old"), None).unwrap();
        for f in ["pipelines/a.bin", "shaders/b.bin", "dstorage/c.bin", "images/d.bin", "images/e.bin"] {
            let p = old.root.join("cache").join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        old
    }

    #[test]
    fn recompile_leaves_old_shaders_behind() {
        for mode in [CacheMode::Copy, CacheMode::Move] {
            let d = tempfile::tempdir().unwrap();
            let z = d.path().join("larp.zip");
            make_zip(&z, LARP_FILES);
            let old = old_with_full_cache(d.path(), &z);
            let new = update_larp(&old, &z, &d.path().join("new"), None, mode, true, &mut |_, _| {}).unwrap();
            assert!(!new.root.join("cache/pipelines").exists());
            assert!(!new.root.join("cache/shaders").exists());
            assert!(new.root.join("cache/dstorage/c.bin").is_file());
            assert!(new.root.join("cache/images/e.bin").is_file());
            // Os shaders antigos continuam na pasta antiga.
            assert!(old.root.join("cache/pipelines/a.bin").is_file());
        }
    }

    #[test]
    fn cache_copy_reports_file_progress() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("larp.zip");
        make_zip(&z, LARP_FILES);
        let old = old_with_full_cache(d.path(), &z);
        let mut passos = Vec::new();
        update_larp(&old, &z, &d.path().join("new"), None, CacheMode::Copy, false, &mut |f, t| passos.push((f, t)))
            .unwrap();
        assert_eq!(passos.first(), Some(&(0, 5)));
        assert_eq!(passos.last(), Some(&(5, 5)));
        assert!(passos.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn failed_update_rolls_back_and_keeps_old_saves() {
        let d = tempfile::tempdir().unwrap();
        let good = d.path().join("good.zip");
        make_zip(&good, LARP_FILES);
        let old = install_larp(&good, &d.path().join("old"), None).unwrap();
        std::fs::create_dir_all(old.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(old.root.join("data/7952987A/saves/S0"), "save").unwrap();
        // Zip cuja build tem um ARQUIVO chamado "data": copiar os saves para lá falha.
        let bad = d.path().join("bad.zip");
        let mut entries = LARP_FILES.to_vec();
        entries.push(("data", "not a folder"));
        make_zip(&bad, &entries);
        let target = d.path().join("new");
        assert!(update_larp(&old, &bad, &target, None, CacheMode::Move, false, &mut |_, _| {}).is_err());
        assert!(!target.exists());
        assert_eq!(std::fs::read_to_string(old.root.join("data/7952987A/saves/S0")).unwrap(), "save");
    }

    #[test]
    fn dependencias_vem_de_outra_build() {
        let d = tempfile::tempdir().unwrap();
        let builds = d.path().join("builds");
        let cnf = builds.join("cnf-1.3.1");
        std::fs::create_dir_all(cnf.join("bin/D3D12")).unwrap();
        std::fs::create_dir_all(cnf.join("bin/fsr")).unwrap();
        std::fs::write(cnf.join("bin/D3D12/D3D12Core.dll"), "d3d").unwrap();
        std::fs::write(cnf.join("bin/fsr/amd_fidelityfx_loader_dx12.dll"), "fsr").unwrap();
        let nova = builds.join("clancy-1.8.3");
        std::fs::create_dir_all(nova.join("bin/D3D12")).unwrap();
        std::fs::write(nova.join("bin/D3D12/WHAT-GOES-HERE.txt"), "x").unwrap();
        assert!(completar_dependencias(&nova.join("bin"), &builds, &[]).is_empty());
        assert_eq!(std::fs::read_to_string(nova.join("bin/D3D12/D3D12Core.dll")).unwrap(), "d3d");
        assert_eq!(std::fs::read_to_string(nova.join("bin/fsr/amd_fidelityfx_loader_dx12.dll")).unwrap(), "fsr");
        // A origem continua igual.
        assert!(cnf.join("bin/D3D12/D3D12Core.dll").is_file());
    }

    #[test]
    fn dependencias_prefere_a_versao_anterior_e_avisa_o_que_falta() {
        let d = tempfile::tempdir().unwrap();
        let builds = d.path().join("builds");
        let velha = d.path().join("fora").join("clancy-1.7.1");
        std::fs::create_dir_all(velha.join("bin/D3D12")).unwrap();
        std::fs::write(velha.join("bin/D3D12/D3D12Core.dll"), "velha").unwrap();
        let outra = builds.join("bogdy-2.1.0");
        std::fs::create_dir_all(outra.join("D3D12")).unwrap();
        std::fs::write(outra.join("D3D12/D3D12Core.dll"), "bogdy").unwrap();
        let nova = builds.join("minixs-2.1.2");
        std::fs::create_dir_all(&nova).unwrap();
        assert_eq!(completar_dependencias(&nova, &builds, &[&velha]), vec!["fsr"]);
        assert_eq!(std::fs::read_to_string(nova.join("D3D12/D3D12Core.dll")).unwrap(), "velha");
    }

    #[test]
    fn single_exe_install_writes_tag() {
        let d = tempfile::tempdir().unwrap();
        let dl = d.path().join(".downloads/ReVictory-RDNA3.exe");
        std::fs::create_dir_all(dl.parent().unwrap()).unwrap();
        std::fs::write(&dl, "exe").unwrap();
        let target = d.path().join("builds/revictory-3.6");
        install_single_exe(&dl, &target, "ReVictory-RDNA3.exe", "v3.6").unwrap();
        assert_eq!(std::fs::read_to_string(target.join("ReVictory-RDNA3.exe")).unwrap(), "exe");
        assert_eq!(installed_tag(&target).as_deref(), Some("v3.6"));
        assert!(!dl.exists());
        assert!(!d.path().join("builds/revictory-3.6.tmp").exists());
        // de novo no mesmo lugar: recusa sem estragar
        std::fs::write(&dl, "exe2").unwrap();
        assert!(install_single_exe(&dl, &target, "ReVictory-RDNA3.exe", "v3.6").is_err());
        assert_eq!(std::fs::read_to_string(target.join("ReVictory-RDNA3.exe")).unwrap(), "exe");
    }

    #[test]
    fn move_dir_copies_nested_tree() {
        let d = tempfile::tempdir().unwrap();
        let from = d.path().join("a");
        std::fs::create_dir_all(from.join("x/y")).unwrap();
        std::fs::write(from.join("x/y/z.txt"), "1").unwrap();
        move_dir(&from, &d.path().join("b")).unwrap();
        assert_eq!(std::fs::read_to_string(d.path().join("b/x/y/z.txt")).unwrap(), "1");
        assert!(!from.exists());
    }
}
