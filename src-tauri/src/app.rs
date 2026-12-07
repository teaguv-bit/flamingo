//! O que os comandos do Tauri fazem, como funções puras sobre a pasta de configuração.
//! (`lib.rs` só embrulha isto em `#[tauri::command]`.)

use crate::builds::larp::{self, LarpInstall, ScarlettResult};
use crate::builds::{Install, Kind};
use crate::catalog;
use crate::download::DownloadError;
use crate::github::{self, Release};
use crate::install;
use crate::config::{BuildEntry, Config};
use crate::model::{Preset, UserSettings};
use crate::session::SessionSummary;
use crate::system::SystemInfo;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const LARP_ID: &str = "larp-amd";
pub const REVICTORY_ID: &str = "revictory";
pub const CNF_ID: &str = "cnf";
pub const DARNER_ID: &str = "darner";

/// Ler-mudar-gravar o config.json um de cada vez (cliques rápidos em Configurações salvam em paralelo).
static CONFIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn config_lock() -> std::sync::MutexGuard<'static, ()> {
    CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Torna `path` a pasta ativa da build, mantendo canal e versões já registradas.
fn ativar(cfg: &mut Config, id: &str, path: PathBuf, settings: UserSettings) {
    match cfg.builds.get_mut(id) {
        Some(e) => {
            e.path = path;
            e.settings = settings;
            e.registrar_ativa();
        }
        None => {
            cfg.builds.insert(id.into(), BuildEntry::new(path, settings));
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildCard {
    pub id: String,
    /// Versão nova publicada (só quando é diferente da instalada).
    pub nova_versao: Option<String>,
    pub novidades: Option<String>,
    /// Tamanho do download, em MB (para o botão Instalar/Atualizar).
    pub download_mb: Option<u64>,
    pub nome: String,
    /// Botões de jogar que a build tem (o CNF não tem Padrão).
    pub presets: Vec<Preset>,
    /// Aviso na tela da build (ex.: CNF experimental).
    pub aviso: Option<String>,
    pub versao: String,
    pub instalada: bool,
    pub recomendada: bool,
    pub shaders_prontos: bool,
    pub settings: UserSettings,
    pub ultima_sessao: SessionSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppState {
    pub system: SystemInfo,
    pub game_dir: Option<PathBuf>,
    pub builds: Vec<BuildCard>,
    pub selected: Option<String>,
}

pub fn build_state(config_dir: &Path, system: SystemInfo, updates: &[UpdateInfo]) -> AppState {
    let cfg = Config::load(config_dir);
    let builds = cfg
        .builds
        .iter()
        .map(|(id, entry)| {
            let install = detect(id, &entry.path);
            let up = updates.iter().find(|u| &u.id == id);
            BuildCard {
                nova_versao: up.filter(|u| u.tem_novidade).map(|u| u.nova.clone()),
                novidades: up.filter(|u| u.tem_novidade).map(|u| format!("{}. {}", u.titulo, u.resumo)),
                download_mb: up.map(|u| u.tamanho_mb),
                id: id.clone(),
                nome: catalog::by_id(id).map_or(id.as_str(), |s| s.nome).into(),
                presets: kind_of(id).presets().to_vec(),
                aviso: kind_of(id).aviso().map(String::from),
                versao: install.as_ref().map(Install::version).unwrap_or_default(),
                instalada: install.is_some(),
                recomendada: id == LARP_ID,
                shaders_prontos: install.as_ref().is_some_and(Install::shaders_prontos),
                settings: entry.settings,
                ultima_sessao: install.as_ref().map(Install::last_session).unwrap_or_default(),
            }
        })
        .collect::<Vec<_>>();
    let mut builds = builds;
    // Builds do catálogo ainda não instaladas aparecem com o botão Instalar.
    for src in catalog::ALL {
        if !builds.iter().any(|b| b.id == src.id) {
            let up = updates.iter().find(|u| u.id == src.id);
            builds.push(BuildCard {
                id: src.id.into(),
                nova_versao: up.map(|u| u.nova.clone()),
                novidades: None,
                download_mb: up.map(|u| u.tamanho_mb),
                nome: src.nome.into(),
                presets: src.kind.presets().to_vec(),
                aviso: src.kind.aviso().map(String::from),
                versao: String::new(),
                instalada: false,
                recomendada: src.id == LARP_ID,
                shaders_prontos: false,
                settings: UserSettings::nosso_melhor_larp(),
                ultima_sessao: SessionSummary::default(),
            });
        }
    }
    AppState { system, game_dir: cfg.game_dir, builds, selected: cfg.selected }
}

/// Adota as instalações larp já existentes (a mais nova). Se o Flamingo ainda não sabe a pasta
/// do jogo, usa a do `game-dir.txt` dela. Devolve os ids adotados.
pub fn adopt_existing(config_dir: &Path, found: &[LarpInstall]) -> Vec<String> {
    let Some(newest) = found.first() else { return vec![] };
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    let settings = cfg.builds.get(LARP_ID).map(|e| e.settings).unwrap_or_else(UserSettings::nosso_melhor_larp);
    ativar(&mut cfg, LARP_ID, newest.root.clone(), settings);
    if cfg.game_dir.is_none() {
        cfg.game_dir = newest.game_dir();
    }
    cfg.selected.get_or_insert_with(|| LARP_ID.into());
    if let Err(e) = cfg.save(config_dir) {
        eprintln!("flamingo: não consegui salvar o config: {e}");
        return vec![];
    }
    vec![LARP_ID.into()]
}

/// Valida a pasta, prepara o `game_scarlett_master.exe`, guarda no config e no game-dir.txt das builds.
pub fn set_game_dir(config_dir: &Path, dir: &Path) -> Result<ScarlettResult, String> {
    larp::validate_game_dir(dir).map_err(|_| "Pasta do jogo inválida: não encontrei o gta6.exe".to_string())?;
    let result = larp::ensure_scarlett(dir).map_err(|e| format!("Não consegui preparar a pasta do jogo: {e}"))?;
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    cfg.game_dir = Some(dir.to_path_buf());
    for (id, entry) in &cfg.builds {
        if let Some(l) = detect(id, &entry.path) {
            l.set_game_dir(dir).map_err(|e| format!("Não consegui gravar a pasta do jogo na build: {e}"))?;
        }
    }
    cfg.save(config_dir).map_err(|e| e.to_string())?;
    Ok(result)
}

pub fn save_settings(config_dir: &Path, id: &str, settings: UserSettings) -> Result<(), String> {
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    let entry = cfg.builds.get_mut(id).ok_or_else(|| format!("Build desconhecida: {id}"))?;
    entry.settings = settings;
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub fn set_auto_atualizar(config_dir: &Path, ligado: bool) -> Result<(), String> {
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    cfg.auto_atualizar = ligado;
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub fn set_ultima_tentativa(config_dir: &Path, versao: &str) -> Result<(), String> {
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    cfg.ultima_tentativa = Some(versao.to_owned());
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub fn save_controles(config_dir: &Path, mut c: crate::controller::Controles) -> Result<(), String> {
    c.sens_mouse = c.sens_mouse.clamp(50, 200);
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    cfg.controles = c;
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub fn reset_settings(config_dir: &Path, id: &str) -> Result<UserSettings, String> {
    let best = UserSettings::nosso_melhor_larp();
    save_settings(config_dir, id, best)?;
    Ok(best)
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub id: String,
    pub nome: String,
    /// Tag instalada (de BUILD.txt), se houver.
    pub instalada: Option<String>,
    /// Versão da release mais nova, para mostrar ("4.5.1").
    pub nova: String,
    pub nova_tag: String,
    pub tem_novidade: bool,
    pub titulo: String,
    pub resumo: String,
    pub tamanho_mb: u64,
}

pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<Release>, String>;
pub type Download<'a> = &'a dyn Fn(&str, &Path, &str, u64, &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError>;

/// Consulta o GitHub uma vez por build do catálogo. Sem rede: lista vazia (nada de erro na tela).
pub fn check_updates(config_dir: &Path, fetch: Fetch) -> Vec<UpdateInfo> {
    let cfg = Config::load(config_dir);
    let mut out = Vec::new();
    for src in catalog::ALL {
        let Ok(releases) = fetch(src.repo) else { continue };
        let Some((rel, asset)) = catalog::latest(&releases, src) else { continue };
        let instalada = cfg.builds.get(src.id).and_then(|e| install::installed_tag(&e.path));
        out.push(UpdateInfo {
            id: src.id.into(),
            nome: src.nome.into(),
            tem_novidade: is_newer(&releases, &rel.tag, instalada.as_deref()),
            instalada,
            nova: github::display_version(&rel.tag),
            nova_tag: rel.tag.clone(),
            titulo: rel.titulo.clone(),
            resumo: rel.resumo.clone(),
            tamanho_mb: asset.size / (1024 * 1024),
        });
    }
    out
}

static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Só uma instalação por vez; enquanto existir, Jogar é recusado.
pub struct InstallGuard(());

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

pub fn begin_install() -> Option<InstallGuard> {
    use std::sync::atomic::Ordering::SeqCst;
    INSTALLING.compare_exchange(false, true, SeqCst, SeqCst).ok().map(|_| InstallGuard(()))
}

pub fn is_installing() -> bool {
    INSTALLING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Erro de instalação em português simples (o detalhe vai para o stderr).
pub fn install_error_text(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        StorageFull => "Pouco espaço no disco para instalar. Libere espaço e tente de novo.",
        PermissionDenied => "Sem permissão para gravar na pasta de builds.",
        InvalidData => "O arquivo baixado não é uma build válida.",
        _ => "Não foi possível instalar. Tente de novo.",
    }
    .into()
}

/// Só é novidade se a instalada for conhecida e aparecer DEPOIS (mais velha) da nova na lista do
/// GitHub (mais nova primeiro). Tag desconhecida ou build própria: nada de "Atualizar".
fn is_newer(releases: &[Release], latest: &str, installed: Option<&str>) -> bool {
    let pos = |t: &str| releases.iter().position(|r| r.tag == t);
    match (installed.and_then(pos), pos(latest)) {
        (Some(i), Some(l)) => i > l,
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SavesInfo {
    pub pasta: PathBuf,
    pub tem_saves: bool,
    pub backups: Vec<crate::saves::BackupInfo>,
    /// O "save de teste do cais" existe neste PC.
    pub save_de_teste: bool,
}

/// Backup/restauração um de cada vez (cliques rápidos em dois botões).
static SAVES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn saves_lock() -> std::sync::MutexGuard<'static, ()> {
    SAVES_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn saves_of(cfg: &Path, id: &str) -> Result<PathBuf, String> {
    build_install(cfg, id).map(|(i, _)| i.saves_dir()).ok_or_else(|| "Essa build não está instalada.".to_string())
}

fn saves_error(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        return e.to_string();
    }
    eprintln!("flamingo: saves: {e}");
    "Não foi possível trocar os saves (pouco espaço ou arquivo em uso). Os saves que estavam lá continuam no lugar.".into()
}

pub fn saves_info(cfg: &Path, id: &str, backups: &Path, dock: &Path) -> Result<SavesInfo, String> {
    let pasta = saves_of(cfg, id)?;
    Ok(SavesInfo {
        tem_saves: std::fs::read_dir(&pasta).map(|mut d| d.next().is_some()).unwrap_or(false),
        pasta,
        backups: crate::saves::list_backups(backups, id),
        save_de_teste: dock.is_dir(),
    })
}

/// Devolve o nome do backup criado.
pub fn backup_saves(cfg: &Path, id: &str, backups: &Path, now: u64) -> Result<String, String> {
    let _lock = saves_lock();
    let dest = crate::saves::backup(&saves_of(cfg, id)?, backups, id, now).map_err(saves_error)?;
    Ok(dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

pub fn restore_saves(cfg: &Path, id: &str, backups: &Path, nome: &str, now: u64, running: &dyn Fn() -> bool) -> Result<(), String> {
    // Só nomes da lista (nada de "..\" vindo da tela).
    if !crate::saves::list_backups(backups, id).iter().any(|b| b.nome == nome) {
        return Err("Esse backup não existe mais.".into());
    }
    load_from(cfg, id, backups, &backups.join(id).join(nome), now, running)
}

pub fn load_test_save(cfg: &Path, id: &str, backups: &Path, dock: &Path, now: u64, running: &dyn Fn() -> bool) -> Result<(), String> {
    load_from(cfg, id, backups, dock, now, running)
}

fn load_from(cfg: &Path, id: &str, backups: &Path, from: &Path, now: u64, running: &dyn Fn() -> bool) -> Result<(), String> {
    let _lock = saves_lock();
    if running() {
        return Err("Feche o jogo antes de trocar os saves.".into());
    }
    let saves = saves_of(cfg, id)?;
    crate::saves::restore(from, &saves, backups, id, now).map(|_| ()).map_err(saves_error)
}

/// Fase mostrada na barra de progresso.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    Baixando,
    Instalando,
    /// Trazendo o cache da versão anterior (feito/total = arquivos).
    Copiando,
    Pronto,
}

/// Instala (ou atualiza, se já houver uma instalação) a versão mais nova da build `id`.
/// Devolve a versão instalada ("4.5.1").
pub fn install_build(
    config_dir: &Path,
    id: &str,
    fetch: Fetch,
    download: Download,
    running: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Fase, u64, u64),
) -> Result<String, String> {
    let src = catalog::by_id(id).ok_or_else(|| format!("Build desconhecida: {id}"))?;
    let releases = fetch(src.repo).map_err(|_| "Sem conexão com o GitHub agora. Tente de novo mais tarde.".to_string())?;
    let (rel, asset) = catalog::latest(&releases, src).ok_or("Nenhuma versão disponível para baixar agora.")?;
    let sha = asset
        .sha256
        .clone()
        .ok_or("Não foi possível conferir o download: essa versão não publica a verificação. Tente outra mais tarde.")?;
    let version = github::display_version(&rel.tag);

    let cfg = Config::load(config_dir);
    let builds_dir = cfg.builds_dir();
    let target = install::target_dir(&builds_dir, id, &version);
    if target.exists() {
        if cfg.builds.get(id).is_some_and(|e| e.path == target) {
            return Err(format!("A versão {version} já está instalada."));
        }
        // Sobra de uma instalação interrompida: os saves nunca saem da pasta antiga, então pode ir.
        std::fs::remove_dir_all(&target).map_err(|e| {
            eprintln!("flamingo: não consegui limpar {}: {e}", target.display());
            install_error_text(&e)
        })?;
    }
    let file = builds_dir.join(".downloads").join(&asset.name);
    download(&asset.url, &file, &sha, asset.size, &mut |feito, total| progress(Fase::Baixando, feito, total))
        .map_err(|e| e.to_string())?;

    if running() {
        let _ = std::fs::remove_file(&file);
        return Err("O jogo já está aberto. Feche o jogo e clique de novo.".into());
    }
    progress(Fase::Instalando, 0, 0);
    let game = cfg.game_dir.as_deref();
    let result = match src.kind {
        Kind::Larp | Kind::Cnf => {
            let old = cfg.builds.get(id).and_then(|e| LarpInstall::detect(&e.path));
            match &old {
                Some(old) => {
                    // Copiado, nunca movido: a versão anterior continua pronta para voltar.
                    let mode = install::CacheMode::Copy;
                    install::update_larp(old, &file, &target, game, mode, rel.recompila, &mut |feito, total| {
                        progress(Fase::Copiando, feito, total)
                    })
                }
                None => install::install_larp(&file, &target, game),
            }
            .map(|l| l.root)
        }
        // Os dados do ReVictory ficam no %LOCALAPPDATA%\revictory: nada a trazer da versão anterior.
        Kind::Revictory => {
            install::install_single_exe(&file, &target, crate::builds::revictory::EXE, &rel.tag).map(|_| target.clone())
        }
        // Dados do Darner em %LOCALAPPDATA%\darner: também nada a trazer.
        Kind::Darner => {
            install::install_single_exe(&file, &target, crate::builds::darner::EXE, &rel.tag).map(|_| target.clone())
        }
    };
    let _ = std::fs::remove_file(&file);
    let new_root = result.map_err(|e| {
        eprintln!("flamingo: instalação falhou: {e}");
        install_error_text(&e)
    })?;
    // A versão instalada fica registrada para toda build (nem todas têm BUILD.txt).
    if let Err(e) = std::fs::write(new_root.join(install::TAG_FILE), &rel.tag) {
        eprintln!("flamingo: não consegui gravar {}: {e}", install::TAG_FILE);
    }

    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    let settings = cfg.builds.get(id).map(|e| e.settings).unwrap_or_else(UserSettings::nosso_melhor_larp);
    ativar(&mut cfg, id, new_root, settings);
    cfg.selected.get_or_insert_with(|| id.into());
    cfg.save(config_dir).map_err(|e| e.to_string())?;
    progress(Fase::Pronto, 0, 0);
    Ok(version)
}

/// A instalação larp registrada para um id, se ainda existir no disco.
fn kind_of(id: &str) -> Kind {
    catalog::by_id(id).map_or(Kind::Larp, |s| s.kind)
}

/// A build registrada com esse id, do tipo que o catálogo diz.
pub fn detect(id: &str, path: &Path) -> Option<Install> {
    catalog::by_id(id).and_then(|s| Install::detect(s.kind, path))
}

pub fn build_install(config_dir: &Path, id: &str) -> Option<(Install, UserSettings)> {
    let cfg = Config::load(config_dir);
    let entry = cfg.builds.get(id)?;
    detect(id, &entry.path).map(|i| (i, entry.settings))
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Level5;
    use crate::system::Vendor;

    fn sys() -> SystemInfo {
        SystemInfo { gpu: "AMD Radeon RX 6600".into(), gpu_vendor: Vendor::Amd, cpu: "R5".into(), ram_gb: 24, controle: None }
    }

    fn fake_larp(parent: &Path, game: Option<&Path>) -> LarpInstall {
        let root = parent.join("larp-amd-4.5.1");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/larp.exe"), "x").unwrap();
        std::fs::write(root.join("bin/launch.ps1"), "x").unwrap();
        if let Some(g) = game {
            std::fs::write(root.join("game-dir.txt"), g.to_string_lossy().as_bytes()).unwrap();
        }
        LarpInstall::detect(&root).unwrap()
    }

    #[test]
    fn state_lists_adopted_larp() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        assert_eq!(adopt_existing(&cfg, &[l]), vec![LARP_ID.to_string()]);
        let st = build_state(&cfg, sys(), &[]);
        let card = &st.builds[0];
        assert_eq!(card.id, LARP_ID);
        assert!(card.instalada);
        assert!(card.recomendada);
        assert_eq!(card.versao, "4.5.1");
        assert!(!card.shaders_prontos);
        assert_eq!(card.settings, UserSettings::nosso_melhor_larp());
        assert_eq!(st.selected.as_deref(), Some(LARP_ID));
    }

    #[test]
    fn adopt_takes_game_dir_from_install() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let game = d.path().join("game");
        let l = fake_larp(d.path(), Some(&game));
        adopt_existing(&cfg, &[l]);
        assert_eq!(build_state(&cfg, sys(), &[]).game_dir, Some(game));
    }

    #[test]
    fn adopt_keeps_user_settings_on_second_run() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        adopt_existing(&cfg, std::slice::from_ref(&l));
        let mut s = UserSettings::nosso_melhor_larp();
        s.graficos = Level5::Baixo;
        save_settings(&cfg, LARP_ID, s).unwrap();
        adopt_existing(&cfg, &[l]);
        assert_eq!(build_state(&cfg, sys(), &[]).builds[0].settings.graficos, Level5::Baixo);
    }

    #[test]
    fn reset_gives_our_best() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        adopt_existing(&cfg, &[fake_larp(d.path(), None)]);
        let mut s = UserSettings::nosso_melhor_larp();
        s.sombras = Level5::MuitoAlto;
        save_settings(&cfg, LARP_ID, s).unwrap();
        assert_eq!(reset_settings(&cfg, LARP_ID).unwrap(), UserSettings::nosso_melhor_larp());
        assert_eq!(build_state(&cfg, sys(), &[]).builds[0].settings, UserSettings::nosso_melhor_larp());
    }

    #[test]
    fn set_game_dir_validates_and_links() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        adopt_existing(&cfg, std::slice::from_ref(&l));
        let game = d.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        assert!(set_game_dir(&cfg, &game).unwrap_err().contains("gta6.exe"));
        std::fs::write(game.join("gta6.exe"), "x").unwrap();
        assert_eq!(set_game_dir(&cfg, &game).unwrap(), ScarlettResult::Linked);
        assert_eq!(l.game_dir(), Some(game.clone()));
        assert_eq!(build_state(&cfg, sys(), &[]).game_dir, Some(game));
    }

    #[test]
    fn concurrent_saves_all_succeed() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        adopt_existing(&cfg, &[fake_larp(d.path(), None)]);
        let levels = [Level5::MuitoBaixo, Level5::Baixo, Level5::Alto, Level5::MuitoAlto];
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let cfg = cfg.clone();
                std::thread::spawn(move || {
                    let mut s = UserSettings::nosso_melhor_larp();
                    s.sombras = levels[i % 4];
                    save_settings(&cfg, LARP_ID, s)
                })
            })
            .collect();
        for h in handles {
            assert!(h.join().unwrap().is_ok());
        }
    }

    const RELEASES: &str = include_str!("../tests/fixtures/releases-larp-amd.json");

    fn fetch_ok(_repo: &str) -> Result<Vec<Release>, String> {
        github::parse_releases(RELEASES)
    }

    fn fetch_offline(_repo: &str) -> Result<Vec<Release>, String> {
        Err("sem rede".into())
    }

    fn zip_bytes(tag: &str) -> Vec<u8> {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        for (n, b) in [("bin/larp.exe", "x".to_string()), ("bin/launch.ps1", "x".to_string()),
                       ("BUILD.txt", format!("larp.exe built from x, tag {tag}, commit y\n"))] {
            z.start_file(n, o).unwrap();
            z.write_all(b.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        buf.into_inner()
    }

    fn fake_download(_url: &str, dest: &Path, _sha: &str, total: u64, p: &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError> {
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, zip_bytes("v2026.12.06-amd-4.5.1")).unwrap();
        p(total, total);
        Ok(())
    }

    fn with_builds_dir(cfg: &Path, dir: &Path) {
        let mut c = Config::load(cfg);
        c.builds_dir = Some(dir.to_path_buf());
        c.game_dir = Some(dir.join("game"));
        c.save(cfg).unwrap();
    }

    #[test]
    fn offline_check_is_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(check_updates(d.path(), &fetch_offline).is_empty());
    }

    #[test]
    fn not_installed_catalog_build_shows_install_card() {
        let d = tempfile::tempdir().unwrap();
        let ups = check_updates(d.path(), &fetch_ok);
        let st = build_state(d.path(), sys(), &ups);
        let card = st.builds.iter().find(|b| b.id == LARP_ID).unwrap();
        assert!(!card.instalada);
        assert_eq!(card.nova_versao.as_deref(), Some("4.5.1"));
        assert_eq!(card.download_mb, Some(121));
    }

    #[test]
    fn update_flag_follows_installed_tag() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        std::fs::write(l.root.join("BUILD.txt"), "built, tag v2026.12.06-amd-4.5, commit x\n").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&l));
        let ups = check_updates(&cfg, &fetch_ok);
        assert!(ups[0].tem_novidade);
        assert_eq!(ups[0].nova, "4.5.1");
        let card = build_state(&cfg, sys(), &ups).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert_eq!(card.nova_versao.as_deref(), Some("4.5.1"));
        assert!(card.novidades.is_some());
        std::fs::write(l.root.join("BUILD.txt"), "built, tag v2026.12.06-amd-4.5.1, commit x\n").unwrap();
        assert!(!check_updates(&cfg, &fetch_ok)[0].tem_novidade);
    }

    #[test]
    fn fresh_install_registers_build() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let mut fases = Vec::new();
        let v = install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |f, _, _| fases.push(f)).unwrap();
        assert_eq!(v, "4.5.1");
        assert_eq!(fases.last(), Some(&Fase::Pronto));
        let c = Config::load(&cfg);
        let e = &c.builds[LARP_ID];
        assert_eq!(e.path, d.path().join("builds").join("larp-amd-4.5.1"));
        assert_eq!(e.settings, UserSettings::nosso_melhor_larp());
        assert_eq!(c.selected.as_deref(), Some(LARP_ID));
        assert_eq!(LarpInstall::detect(&e.path).unwrap().game_dir(), Some(d.path().join("builds").join("game")));
        assert!(!d.path().join("builds/.downloads/larp-amd-fix-4.5.1.zip").exists());
    }

    #[test]
    fn update_keeps_settings_and_saves() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let old = fake_larp(d.path(), None);
        std::fs::create_dir_all(old.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(old.root.join("data/7952987A/saves/S0"), "save").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&old));
        with_builds_dir(&cfg, &d.path().join("builds"));
        let mut s = UserSettings::nosso_melhor_larp();
        s.graficos = Level5::Alto;
        save_settings(&cfg, LARP_ID, s).unwrap();
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}).unwrap();
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_eq!(e.settings.graficos, Level5::Alto);
        assert_eq!(std::fs::read_to_string(e.path.join("data/7952987A/saves/S0")).unwrap(), "save");
    }

    #[test]
    fn asset_without_digest_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let no_digest = |_: &str| {
            github::parse_releases(r#"[{"tag_name":"v1-amd-1.0","assets":[{"name":"larp-amd-fix-1.0.zip","size":5,"browser_download_url":"https://x"}]}]"#)
        };
        let err = install_build(&cfg, LARP_ID, &no_digest, &fake_download, &|| false, &mut |_, _, _| {}).unwrap_err();
        assert!(err.contains("conferir"), "{err}");
        assert!(Config::load(&cfg).builds.is_empty());
    }

    #[test]
    fn game_opened_during_download_aborts_install() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let err = install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| true, &mut |_, _, _| {}).unwrap_err();
        assert_eq!(err, "O jogo já está aberto. Feche o jogo e clique de novo.");
        assert!(Config::load(&cfg).builds.is_empty());
        assert!(!d.path().join("builds/larp-amd-4.5.1").exists());
    }

    #[test]
    fn leftover_unregistered_target_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        std::fs::create_dir_all(d.path().join("builds/larp-amd-4.5.1/bin")).unwrap();
        assert_eq!(install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}).unwrap(), "4.5.1");
        assert!(LarpInstall::detect(&d.path().join("builds/larp-amd-4.5.1")).is_some());
    }

    #[test]
    fn updating_adopted_install_leaves_it_intact() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let old = fake_larp(d.path(), None);
        std::fs::create_dir_all(old.root.join("cache")).unwrap();
        std::fs::write(old.root.join("cache/p.bin"), "c").unwrap();
        std::fs::create_dir_all(old.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(old.root.join("data/7952987A/saves/S0"), "save").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&old));
        with_builds_dir(&cfg, &d.path().join("builds"));
        let mut fases = Vec::new();
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |f, _, _| fases.push(f)).unwrap();
        assert!(fases.contains(&Fase::Copiando));
        assert!(old.root.join("cache/p.bin").is_file());
        assert!(old.root.join("data/7952987A/saves/S0").is_file());
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert!(e.path.join("cache/p.bin").is_file());
    }

    #[test]
    fn atualizar_dentro_de_builds_mantem_cache_da_versao_antiga() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let old = fake_larp(&d.path().join("builds").join("velha"), None);
        std::fs::create_dir_all(old.root.join("cache")).unwrap();
        std::fs::write(old.root.join("cache/p.bin"), "c").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&old));
        with_builds_dir(&cfg, &d.path().join("builds"));
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}).unwrap();
        // A versão antiga continua pronta para voltar (cache copiado, não movido).
        assert!(old.root.join("cache/p.bin").is_file());
        assert!(Config::load(&cfg).builds[LARP_ID].path.join("cache/p.bin").is_file());
    }

    #[test]
    fn unknown_installed_tag_is_not_news() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        adopt_existing(&cfg, std::slice::from_ref(&l));
        // sem BUILD.txt
        assert!(!check_updates(&cfg, &fetch_ok)[0].tem_novidade);
        // tag que não está na lista (build própria/mais nova)
        std::fs::write(l.root.join("BUILD.txt"), "built, tag v2027.01.01-amd-9.9, commit x\n").unwrap();
        assert!(!check_updates(&cfg, &fetch_ok)[0].tem_novidade);
    }

    #[test]
    fn install_guard_is_exclusive() {
        let g = begin_install().unwrap();
        assert!(begin_install().is_none());
        assert!(is_installing());
        drop(g);
        assert!(!is_installing());
        assert!(begin_install().is_some());
    }

    #[test]
    fn install_errors_are_plain() {
        use std::io::{Error, ErrorKind};
        assert_eq!(install_error_text(&Error::from(ErrorKind::StorageFull)), "Pouco espaço no disco para instalar. Libere espaço e tente de novo.");
        assert_eq!(install_error_text(&Error::from(ErrorKind::PermissionDenied)), "Sem permissão para gravar na pasta de builds.");
        assert_eq!(install_error_text(&Error::new(ErrorKind::InvalidData, "invalid Zip archive")), "O arquivo baixado não é uma build válida.");
        assert_eq!(install_error_text(&Error::other("x")), "Não foi possível instalar. Tente de novo.");
    }

    #[test]
    fn config_from_020_loads_as_larp() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        std::fs::create_dir_all(&cfg).unwrap();
        let json = format!(
            r#"{{"game_dir":null,"builds":{{"larp-amd":{{"path":{},"settings":{}}}}},"selected":"larp-amd"}}"#,
            serde_json::to_string(&l.root).unwrap(),
            serde_json::to_string(&UserSettings::nosso_melhor_larp()).unwrap()
        );
        std::fs::write(cfg.join("config.json"), json).unwrap();
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert!(card.instalada);
        assert_eq!(card.nome, "larp-amd");
        let (inst, _) = build_install(&cfg, LARP_ID).unwrap();
        assert_eq!(inst, Install::Larp(l));
    }

    const REV_RELEASES: &str = include_str!("../tests/fixtures/releases-revictory.json");

    fn fetch_by_repo(repo: &str) -> Result<Vec<Release>, String> {
        github::parse_releases(if repo.contains("ReVictory") { REV_RELEASES } else { RELEASES })
    }

    fn fake_exe_download(_url: &str, dest: &Path, _sha: &str, total: u64, p: &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError> {
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, "exe").unwrap();
        p(total, total);
        Ok(())
    }

    #[test]
    fn revictory_fresh_install_registers() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let v = install_build(&cfg, REVICTORY_ID, &fetch_by_repo, &fake_exe_download, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(v, "3.6");
        let e = &Config::load(&cfg).builds[REVICTORY_ID];
        assert_eq!(e.path, d.path().join("builds").join("revictory-3.6"));
        assert!(e.path.join("ReVictory-RDNA3.exe").is_file());
        assert_eq!(e.settings, UserSettings::nosso_melhor_larp());
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == REVICTORY_ID).unwrap();
        assert!(card.instalada);
        assert_eq!(card.versao, "3.6");
        assert_eq!(card.nome, "ReVictory");
    }

    #[test]
    fn revictory_update_keeps_settings_and_old_folder() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let old = d.path().join("builds/revictory-3.5");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("ReVictory-RDNA3.exe"), "old").unwrap();
        std::fs::write(old.join("FLAMINGO-TAG.txt"), "v3.5").unwrap();
        let mut s = UserSettings::nosso_melhor_larp();
        s.graficos = Level5::Alto;
        {
            let mut c = Config::load(&cfg);
            c.builds.insert(REVICTORY_ID.into(), BuildEntry::new(old.clone(), s));
            c.save(&cfg).unwrap();
        }
        let ups = check_updates(&cfg, &fetch_by_repo);
        let up = ups.iter().find(|u| u.id == REVICTORY_ID).unwrap();
        assert!(up.tem_novidade);
        assert_eq!(up.nova, "3.6");
        install_build(&cfg, REVICTORY_ID, &fetch_by_repo, &fake_exe_download, &|| false, &mut |_, _, _| {}).unwrap();
        let e = &Config::load(&cfg).builds[REVICTORY_ID];
        assert_eq!(e.settings.graficos, Level5::Alto);
        assert!(e.path.ends_with("revictory-3.6"));
        assert!(old.join("ReVictory-RDNA3.exe").is_file());
    }

    const CNF_RELEASES: &str = include_str!("../tests/fixtures/releases-cnf.json");

    fn fake_cnf_download(_url: &str, dest: &Path, _sha: &str, total: u64, p: &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError> {
        use std::io::Write;
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dest).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for n in ["Larp/bin/larp.exe", "Larp/bin/launch.ps1", "Larp/options.ini"] {
            z.start_file(n, o).unwrap();
            z.write_all(b"x").unwrap();
        }
        z.finish().unwrap();
        p(total, total);
        Ok(())
    }

    #[test]
    fn cnf_full_zip_installs_and_card_is_experimental() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let fetch = |_: &str| github::parse_releases(CNF_RELEASES);
        let v = install_build(&cfg, CNF_ID, &fetch, &fake_cnf_download, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(v, "1.2.3-amd.2");
        let e = &Config::load(&cfg).builds[CNF_ID];
        assert!(e.path.join("bin/launch.ps1").is_file());
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == CNF_ID).unwrap();
        assert!(card.instalada);
        assert_eq!(card.versao, "1.2.3-amd.2");
        assert_eq!(card.presets, vec![Preset::SeriesS, Preset::SeriesX]);
        assert!(card.aviso.as_deref().is_some_and(|a| a.starts_with("Experimental")));
        let larp = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert_eq!(larp.presets, vec![Preset::Padrao, Preset::SeriesS, Preset::SeriesX]);
        assert_eq!(larp.aviso, None);
    }

    #[test]
    fn darner_fresh_install_registers() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let fetch = |_: &str| github::parse_releases(include_str!("../tests/fixtures/releases-darner.json"));
        let v = install_build(&cfg, DARNER_ID, &fetch, &fake_exe_download, &|| false, &mut |_, _, _| {}).unwrap();
        assert_eq!(v, "2026.12.04.01");
        let e = &Config::load(&cfg).builds[DARNER_ID];
        assert!(e.path.join("darner.exe").is_file());
        assert!(e.path.ends_with("darner-2026.12.04.01"));
    }

    #[test]
    fn restore_refused_while_game_runs() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        adopt_existing(&cfg, std::slice::from_ref(&l));
        let saves = l.root.join("data/7952987A/saves/0009000000000001");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("S"), "atual").unwrap();
        let backups = d.path().join("backups");
        let nome = backup_saves(&cfg, LARP_ID, &backups, 0).unwrap();
        std::fs::write(saves.join("S"), "novo").unwrap();
        let err = restore_saves(&cfg, LARP_ID, &backups, &nome, 5, &|| true).unwrap_err();
        assert_eq!(err, "Feche o jogo antes de trocar os saves.");
        assert_eq!(std::fs::read_to_string(saves.join("S")).unwrap(), "novo");
        restore_saves(&cfg, LARP_ID, &backups, &nome, 5, &|| false).unwrap();
        assert_eq!(std::fs::read_to_string(saves.join("S")).unwrap(), "atual");
        let info = saves_info(&cfg, LARP_ID, &backups, &d.path().join("sem-cais")).unwrap();
        assert!(info.tem_saves);
        assert_eq!(info.backups.len(), 2, "o backup feito + o automático");
        assert!(!info.save_de_teste);
    }

    #[test]
    fn dock_save_only_when_folder_exists() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(d.path(), None);
        adopt_existing(&cfg, std::slice::from_ref(&l));
        let dock = d.path().join("cais");
        std::fs::create_dir_all(dock.join("0009000000000001")).unwrap();
        std::fs::write(dock.join("0009000000000001/S"), "cais").unwrap();
        assert!(saves_info(&cfg, LARP_ID, &d.path().join("b"), &dock).unwrap().save_de_teste);
        load_test_save(&cfg, LARP_ID, &d.path().join("b"), &dock, 1, &|| false).unwrap();
        assert_eq!(std::fs::read_to_string(l.root.join("data/7952987A/saves/0009000000000001/S")).unwrap(), "cais");
        assert!(backup_saves(&cfg, "nao-existe", &d.path().join("b"), 1).is_err());
    }

    #[test]
    fn auto_update_switch_saved() {
        let d = tempfile::tempdir().unwrap();
        set_auto_atualizar(d.path(), false).unwrap();
        assert!(!Config::load(d.path()).auto_atualizar);
    }

    #[test]
    fn controls_saved_and_clamped() {
        use crate::controller::{Controles, Icones};
        let d = tempfile::tempdir().unwrap();
        save_controles(d.path(), Controles { icones: Icones::Playstation, sens_mouse: 900 }).unwrap();
        let c = Config::load(d.path()).controles;
        assert_eq!(c.icones, Icones::Playstation);
        assert_eq!(c.sens_mouse, 200);
    }

    #[test]
    fn unknown_build_errors() {
        let d = tempfile::tempdir().unwrap();
        assert!(save_settings(d.path(), "nope", UserSettings::nosso_melhor_larp()).is_err());
    }
}
