//! O que os comandos do Tauri fazem, como funções puras sobre a pasta de configuração.
//! (`lib.rs` só embrulha isto em `#[tauri::command]`.)

use crate::builds::larp::{self, LarpInstall, ScarlettResult};
use crate::builds::{Install, Kind};
use crate::catalog;
use crate::download::DownloadError;
use crate::github::{self, Release};
use crate::install;
use crate::config::{BuildEntry, Canal, Config};
use crate::estaveis::{Estavel, Lista};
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
    pub canal: Canal,
    /// Versão estável da lista assinada (None: a build ainda não tem estável).
    pub estavel: Option<String>,
    /// Última versão publicada pelo autor.
    pub mais_nova: Option<String>,
    /// A versão alvo é mais velha que a instalada ("Trocar para", não "Atualizar").
    pub voltar: bool,
    /// A tela pode oferecer "Recompilar shaders" (larp/CNF).
    pub reseta_shaders: bool,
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
                recomendada: id == CNF_ID,
                shaders_prontos: install.as_ref().is_some_and(Install::shaders_prontos),
                settings: entry.settings,
                ultima_sessao: install.as_ref().map(Install::last_session).unwrap_or_default(),
                canal: entry.canal,
                estavel: up.and_then(|u| u.estavel.clone()),
                mais_nova: up.and_then(|u| u.mais_nova.clone()),
                voltar: up.is_some_and(|u| u.tem_novidade && u.voltar),
                reseta_shaders: matches!(install, Some(Install::Larp(_) | Install::Cnf(_)))
                    && entry.path.starts_with(cfg.builds_dir()),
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
                recomendada: src.id == CNF_ID,
                shaders_prontos: false,
                settings: UserSettings::nosso_melhor_larp(),
                ultima_sessao: SessionSummary::default(),
                canal: Canal::default(),
                estavel: up.and_then(|u| u.estavel.clone()),
                mais_nova: up.and_then(|u| u.mais_nova.clone()),
                voltar: false,
                reseta_shaders: false,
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
    pub canal: Canal,
    pub estavel: Option<String>,
    pub mais_nova: Option<String>,
    /// A versão alvo é mais velha que a instalada.
    pub voltar: bool,
}

/// A versão que a build deve ter, conforme o canal.
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo {
    pub tag: String,
    pub versao: String,
    pub url: String,
    pub sha256: String,
    pub tamanho: u64,
    pub recompila: bool,
    pub asset: String,
    pub titulo: String,
    pub resumo: String,
    /// Veio da lista de estáveis.
    pub estavel: bool,
}

/// Estável com entrada na lista: a da lista (repo sempre do catálogo). Senão: a mais nova do GitHub.
pub fn alvo(canal: Canal, id: &str, lista: Option<&Lista>, releases: &[Release]) -> Option<Alvo> {
    let src = catalog::by_id(id)?;
    let estavel: Option<&Estavel> = lista.and_then(|l| l.builds.get(id)).filter(|_| canal == Canal::Estavel);
    if let Some(e) = estavel {
        let rel = releases.iter().find(|r| r.tag == e.tag);
        return Some(Alvo {
            tag: e.tag.clone(),
            versao: github::display_version(&e.tag),
            url: format!("https://github.com/{}/releases/download/{}/{}", src.repo, e.tag, e.asset),
            sha256: e.sha256.clone(),
            tamanho: e.tamanho,
            recompila: e.recompila,
            asset: e.asset.clone(),
            titulo: "Versão estável".into(),
            resumo: rel.map(|r| r.resumo.clone()).unwrap_or_default(),
            estavel: true,
        });
    }
    let (rel, asset) = catalog::latest(releases, src)?;
    Some(Alvo {
        versao: github::display_version(&rel.tag),
        url: asset.url.clone(),
        sha256: asset.sha256.clone().unwrap_or_default(),
        tamanho: asset.size,
        recompila: rel.recompila,
        asset: asset.name.clone(),
        titulo: rel.titulo.clone(),
        resumo: rel.resumo.clone(),
        tag: rel.tag,
        estavel: false,
    })
}

/// Apaga shaders e pipelines da versão ativa (larp/CNF): a próxima partida compila do zero.
/// Saves e o resto do cache ficam.
pub fn resetar_shaders(config_dir: &Path, id: &str, running: &dyn Fn() -> bool) -> Result<(), String> {
    if running() {
        return Err("Feche o jogo antes de recompilar os shaders.".into());
    }
    let cfg = Config::load(config_dir);
    let e = cfg.builds.get(id).ok_or("Instale a build primeiro.")?;
    let Some(Install::Larp(l) | Install::Cnf(l)) = detect(id, &e.path) else {
        return Err("Essa build não tem essa opção.".into());
    };
    if !l.root.starts_with(cfg.builds_dir()) {
        return Err("Essa pasta não foi instalada pelo Flamingo; ele não apaga nada nela.".into());
    }
    for d in ["pipelines", "shaders"] {
        let p = l.root.join("cache").join(d);
        if p.exists() {
            std::fs::remove_dir_all(&p).map_err(|e| install_error_text(&e))?;
        }
    }
    Ok(())
}

/// Muda o canal de uma build instalada (a troca de versão vem depois, pelo install_build).
pub fn set_canal(config_dir: &Path, id: &str, canal: Canal, running: &dyn Fn() -> bool) -> Result<(), String> {
    if running() {
        return Err("Feche o jogo antes de trocar de versão.".into());
    }
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    let e = cfg.builds.get_mut(id).ok_or("Instale a build primeiro.")?;
    e.canal = canal;
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<Release>, String>;
pub type Download<'a> = &'a dyn Fn(&str, &Path, &str, u64, &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError>;

/// Consulta o GitHub uma vez por build do catálogo. Sem rede: lista vazia (nada de erro na tela).
pub fn check_updates(config_dir: &Path, fetch: Fetch, lista: Option<&Lista>) -> Vec<UpdateInfo> {
    let cfg = Config::load(config_dir);
    let mut out = Vec::new();
    for src in catalog::ALL {
        // Sem rede a estável ainda é conhecida (lista guardada); a mais nova não.
        let releases = fetch(src.repo).unwrap_or_default();
        let canal = cfg.builds.get(src.id).map(|e| e.canal).unwrap_or_default();
        let Some(a) = alvo(canal, src.id, lista, &releases) else { continue };
        let instalada = cfg.builds.get(src.id).and_then(|e| install::installed_tag(&e.path));
        let pos = |t: &str| releases.iter().position(|r| r.tag == t);
        // Estável sem lista nenhuma (nunca baixada): a instalada fica onde está.
        let estavel_sem_lista = canal == Canal::Estavel && lista.is_none();
        let tem_novidade = if a.estavel {
            instalada.as_deref().is_some_and(|i| i != a.tag)
        } else if estavel_sem_lista {
            false
        } else {
            is_newer(&releases, &a.tag, instalada.as_deref())
        };
        let voltar = match (instalada.as_deref().and_then(pos), pos(&a.tag)) {
            (Some(i), Some(l)) => l > i,
            _ => false,
        };
        out.push(UpdateInfo {
            id: src.id.into(),
            nome: src.nome.into(),
            tem_novidade,
            instalada,
            nova: a.versao.clone(),
            nova_tag: a.tag.clone(),
            titulo: a.titulo.clone(),
            resumo: a.resumo.clone(),
            tamanho_mb: a.tamanho / (1024 * 1024),
            canal,
            estavel: lista.and_then(|l| l.builds.get(src.id)).map(|e| github::display_version(&e.tag)),
            mais_nova: catalog::latest(&releases, src).map(|(r, _)| github::display_version(&r.tag)),
            voltar,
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
    match (installed.map(|t| (t, pos(t))), pos(latest)) {
        (Some((_, Some(i))), Some(l)) => i > l,
        // A instalada já saiu da página (a API traz só as mais novas): é mais velha que todas.
        (Some((t, None)), Some(_)) => t != latest,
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
    crate::saves::restore(from, &saves, backups, id, now).map_err(saves_error)?;
    // Com um save só, o que foi carregado aqui é o que segue para as outras builds.
    marcar_jogada(cfg, id)
}

fn marcar_jogada(config_dir: &Path, id: &str) -> Result<(), String> {
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    if cfg.ultima_jogada.as_deref() == Some(id) {
        return Ok(());
    }
    cfg.ultima_jogada = Some(id.to_owned());
    cfg.save(config_dir).map_err(|e| e.to_string())
}

pub fn set_save_unico(config_dir: &Path, ligado: bool) -> Result<(), String> {
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    cfg.save_unico = ligado;
    if ligado {
        // Religado: a próxima partida parte do save mais novo, não de uma build de antes.
        cfg.ultima_jogada = None;
    }
    cfg.save(config_dir).map_err(|e| e.to_string())
}

/// Um save só: antes de jogar `id`, traz os saves da última build jogada (ou, sem registro, os
/// mais novos entre as builds), guardando antes os de `id` num backup. Devolve de qual build veio.
pub fn save_unico_antes_de_jogar(
    config_dir: &Path,
    id: &str,
    backups: &Path,
    now: u64,
    running: &dyn Fn() -> bool,
) -> Result<Option<String>, String> {
    let _lock = saves_lock();
    let cfg = Config::load(config_dir);
    if !cfg.save_unico {
        return Ok(None);
    }
    if running() {
        return Err("O jogo já está aberto.".into());
    }
    let destino = saves_of(config_dir, id)?;
    let com_saves = |p: &Path| crate::saves::newest(p).is_some();
    let da_ultima = cfg
        .ultima_jogada
        .as_deref()
        .filter(|u| *u != id)
        .and_then(|u| saves_of(config_dir, u).ok().filter(|p| com_saves(p)).map(|p| (u.to_owned(), p)));
    let origem = match (&cfg.ultima_jogada, da_ultima) {
        (_, Some(o)) => Some(o),
        // A última jogada foi esta mesma: nada a trazer.
        (Some(u), None) if u == id => None,
        // Sem registro (ou a build de antes sumiu): a de saves mais novos, se forem mais novos que os daqui.
        _ => cfg
            .builds
            .keys()
            .filter(|k| k.as_str() != id)
            .filter_map(|k| saves_of(config_dir, k).ok().and_then(|p| crate::saves::newest(&p).map(|t| (t, k.clone(), p))))
            .max_by_key(|(t, _, _)| *t)
            .filter(|(t, _, _)| Some(*t) > crate::saves::newest(&destino))
            .map(|(_, k, p)| (k, p)),
    };
    let veio = match origem {
        Some((k, p)) if p != destino => {
            crate::saves::restore(&p, &destino, backups, id, now).map_err(saves_error)?;
            Some(k)
        }
        _ => None,
    };
    drop(_lock);
    marcar_jogada(config_dir, id)?;
    Ok(veio)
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

/// A pasta, dentro da pasta de builds, onde a versão `tag` já está instalada (registrada ou na
/// pasta padrão). Pasta adotada (fora da pasta de builds) nunca vira destino de troca.
fn pasta_no_pc(cfg: &Config, id: &str, tag: &str, versao: &str) -> Option<PathBuf> {
    let builds_dir = cfg.builds_dir();
    cfg.builds
        .get(id)
        .and_then(|e| e.versoes.get(tag).cloned())
        .into_iter()
        .chain(std::iter::once(install::target_dir(&builds_dir, id, versao)))
        .filter(|p| p.starts_with(&builds_dir))
        .find(|p| detect(id, p).is_some() && install::installed_tag(p).as_deref() == Some(tag))
}

/// Ativa `pasta` (versão já no PC): saves e controles da ativa vão junto (larp/CNF, com backup).
fn trocar_para_pasta(config_dir: &Path, id: &str, pasta: PathBuf, backups: &Path, now: u64) -> Result<(), String> {
    let cfg = Config::load(config_dir);
    let kind = catalog::by_id(id).map(|s| s.kind);
    let ativa = cfg.builds.get(id).map(|e| e.path.clone()).filter(|p| p.is_dir());
    if let (Some(Kind::Larp | Kind::Cnf | Kind::Clancy), Some(de)) = (kind, ativa.as_deref()) {
        install::trocar_dados(de, &pasta, backups, id, now).map_err(|e| {
            eprintln!("flamingo: troca de versão falhou: {e}");
            install_error_text(&e)
        })?;
    }
    let _lock = config_lock();
    let mut cfg = Config::load(config_dir);
    let settings = cfg.builds.get(id).map(|e| e.settings).unwrap_or_else(UserSettings::nosso_melhor_larp);
    ativar(&mut cfg, id, pasta, settings);
    cfg.selected.get_or_insert_with(|| id.into());
    cfg.save(config_dir).map_err(|e| e.to_string())
}

/// Troca de versão pelo seletor, sem internet: grava o canal e, se a versão dele já está no PC,
/// ativa a pasta dela na hora. `releases`: as do GitHub já consultadas; `lista`: a guardada.
/// Ok(true): pronta (trocou, ou já estava nela). Ok(false): essa versão precisa ser baixada.
#[allow(clippy::too_many_arguments)]
pub fn trocar_versao(
    config_dir: &Path,
    id: &str,
    canal: Canal,
    releases: &[Release],
    lista: Option<&Lista>,
    running: &dyn Fn() -> bool,
    backups: &Path,
    now: u64,
) -> Result<bool, String> {
    set_canal(config_dir, id, canal, running)?;
    let Some(a) = alvo(canal, id, lista, releases) else { return Ok(false) };
    let cfg = Config::load(config_dir);
    let ativa = cfg.builds.get(id).map(|e| e.path.clone());
    if ativa.as_deref().and_then(install::installed_tag).as_deref() == Some(a.tag.as_str()) {
        return Ok(true);
    }
    let Some(pasta) = pasta_no_pc(&cfg, id, &a.tag, &a.versao) else { return Ok(false) };
    if running() {
        return Err("Feche o jogo antes de trocar de versão.".into());
    }
    trocar_para_pasta(config_dir, id, pasta, backups, now)?;
    Ok(true)
}

/// Deixa a build `id` na versão alvo do seu canal: troca de pasta se essa versão já está no PC
/// (saves vão junto, com backup), senão baixa e instala. Devolve a versão ("4.5.1").
#[allow(clippy::too_many_arguments)]
pub fn install_build(
    config_dir: &Path,
    id: &str,
    fetch: Fetch,
    download: Download,
    running: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Fase, u64, u64),
    lista: Option<&Lista>,
    backups: &Path,
    now: u64,
) -> Result<String, String> {
    let src = catalog::by_id(id).ok_or_else(|| format!("Build desconhecida: {id}"))?;
    let fetched = fetch(src.repo);
    let cfg = Config::load(config_dir);
    let canal = cfg.builds.get(id).map(|e| e.canal).unwrap_or_default();
    let a = alvo(canal, id, lista, fetched.as_deref().unwrap_or(&[])).ok_or_else(|| {
        if fetched.is_err() { "Sem conexão com o GitHub agora. Tente de novo mais tarde." } else { "Nenhuma versão disponível para baixar agora." }
            .to_string()
    })?;
    let version = a.versao.clone();
    let builds_dir = cfg.builds_dir();
    let mut target = install::target_dir(&builds_dir, id, &version);
    let ativa = cfg.builds.get(id).map(|e| e.path.clone());
    if ativa.as_deref().and_then(install::installed_tag).as_deref() == Some(a.tag.as_str()) {
        return Err(format!("A versão {version} já está instalada."));
    }

    // Essa versão já está no PC (registrada, ou na pasta padrão): só troca.
    if let Some(pasta) = pasta_no_pc(&cfg, id, &a.tag, &version) {
        if running() {
            return Err("O jogo já está aberto. Feche o jogo e clique de novo.".into());
        }
        progress(Fase::Instalando, 0, 0);
        trocar_para_pasta(config_dir, id, pasta, backups, now)?;
        progress(Fase::Pronto, 0, 0);
        return Ok(version);
    }

    if a.sha256.is_empty() {
        return Err("Não foi possível conferir o download: essa versão não publica a verificação. Tente outra mais tarde.".into());
    }
    // Outra tag com o mesmo número de versão (ex.: "amd-4.5.1" e "v…-amd-4.5.1"): a pasta padrão
    // é de uma versão em uso ou registrada; instala ao lado, com a tag no nome, e nunca apaga aquela.
    let protegida = |p: &Path| {
        ativa.as_deref() == Some(p) || cfg.builds.get(id).is_some_and(|e| e.versoes.values().any(|v| v == p))
    };
    if protegida(&target) {
        let tag_limpa: String = a.tag.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect();
        target = builds_dir.join(format!("{id}-{tag_limpa}"));
        if protegida(&target) {
            return Err(format!("A versão {version} já está instalada."));
        }
    }
    if target.exists() {
        // Sobra de uma instalação interrompida: os saves nunca saem da pasta antiga, então pode ir.
        std::fs::remove_dir_all(&target).map_err(|e| {
            eprintln!("flamingo: não consegui limpar {}: {e}", target.display());
            install_error_text(&e)
        })?;
    }
    let file = builds_dir.join(".downloads").join(&a.asset);
    download(&a.url, &file, &a.sha256, a.tamanho, &mut |feito, total| progress(Fase::Baixando, feito, total))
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
                    install::update_larp(old, &file, &target, game, mode, a.recompila, &mut |feito, total| {
                        progress(Fase::Copiando, feito, total)
                    })
                }
                None => install::install_larp(&file, &target, game),
            }
            .map(|l| l.root)
        }
        // Os dados do ReVictory ficam no %LOCALAPPDATA%\revictory: nada a trazer da versão anterior.
        Kind::Revictory => {
            install::install_single_exe(&file, &target, crate::builds::revictory::EXE, &a.tag).map(|_| target.clone())
        }
        // Dados da Bogdy em %LOCALAPPDATA%\VIctoryBogdy: nada a trazer; só o zip da versão (e o
        // D3D12\ e o fsr\, se essa versão vier sem eles).
        Kind::Bogdy => install::install_zip(&file, &target, &|p| {
            crate::builds::bogdy::BogdyInstall::detect_with_home(p, PathBuf::new()).is_some()
        })
        .map(|_| {
            let anterior: Vec<&Path> = ativa.as_deref().into_iter().collect();
            avisar_dependencias(install::completar_dependencias(&target, &builds_dir, &anterior));
            target.clone()
        }),
        // A Clancy guarda saves e cache na pasta da versão, como o larp: vêm da anterior. O zip não
        // traz o Direct3D 12 nem o FSR (o launcher dela baixa): vêm de outra build instalada.
        Kind::Clancy => {
            let old = ativa.clone().filter(|p| crate::builds::clancy::ClancyInstall::detect(p).is_some());
            install::install_zip(&file, &target, &|p| crate::builds::clancy::ClancyInstall::detect(p).is_some()).and_then(|_| {
                if let Some(old) = &old {
                    install::trazer_da_anterior(old, &target, install::CacheMode::Copy, a.recompila, &mut |feito, total| {
                        progress(Fase::Copiando, feito, total)
                    })?;
                }
                let anterior: Vec<PathBuf> = old.iter().map(|o| o.join("bin")).collect();
                let anterior: Vec<&Path> = anterior.iter().map(PathBuf::as_path).collect();
                avisar_dependencias(install::completar_dependencias(&target.join("bin"), &builds_dir, &anterior));
                Ok(target.clone())
            })
        }
        // Dados do VODKA em %LOCALAPPDATA%\\vodka: nada a trazer; D3D12\\ e fsr\\ de outra build.
        Kind::Vodka => install::install_zip(&file, &target, &|p| crate::builds::vodka::VodkaInstall::detect(p).is_some()).map(|_| {
            let anterior: Vec<&Path> = ativa.as_deref().into_iter().collect();
            avisar_dependencias(install::completar_dependencias(&target, &builds_dir, &anterior));
            target.clone()
        }),
        // Dados do MiniXS em %LOCALAPPDATA%\minixs: nada a trazer; D3D12\ e fsr\ de outra build.
        Kind::MiniXs => {
            install::install_single_exe(&file, &target, crate::builds::minixs::EXE, &a.tag).map(|_| {
                let anterior: Vec<&Path> = ativa.as_deref().into_iter().collect();
                avisar_dependencias(install::completar_dependencias(&target, &builds_dir, &anterior));
                target.clone()
            })
        }
        // Dados do Darner em %LOCALAPPDATA%\darner: também nada a trazer.
        Kind::Darner => {
            install::install_single_exe(&file, &target, crate::builds::darner::EXE, &a.tag).map(|_| target.clone())
        }
    };
    let _ = std::fs::remove_file(&file);
    let new_root = result.map_err(|e| {
        eprintln!("flamingo: instalação falhou: {e}");
        install_error_text(&e)
    })?;
    // A versão instalada fica registrada para toda build (nem todas têm BUILD.txt).
    if let Err(e) = std::fs::write(new_root.join(install::TAG_FILE), &a.tag) {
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

fn avisar_dependencias(faltando: Vec<&str>) {
    if !faltando.is_empty() {
        eprintln!("flamingo: nenhuma build instalada tinha {}", faltando.join(" e "));
    }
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
        assert!(!card.recomendada, "a recomendada agora é a CNF");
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
        assert!(check_updates(d.path(), &fetch_offline, None).is_empty());
    }

    #[test]
    fn not_installed_catalog_build_shows_install_card() {
        let d = tempfile::tempdir().unwrap();
        let ups = check_updates(d.path(), &fetch_ok, None);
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
        // Canal Mais nova: segue a última release (a Estável sem lista fica parada).
        set_canal(&cfg, LARP_ID, Canal::MaisNova, &|| false).unwrap();
        let ups = check_updates(&cfg, &fetch_ok, None);
        assert!(ups[0].tem_novidade);
        assert_eq!(ups[0].nova, "4.5.1");
        let card = build_state(&cfg, sys(), &ups).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert_eq!(card.nova_versao.as_deref(), Some("4.5.1"));
        assert!(card.novidades.is_some());
        std::fs::write(l.root.join("BUILD.txt"), "built, tag v2026.12.06-amd-4.5.1, commit x\n").unwrap();
        assert!(!check_updates(&cfg, &fetch_ok, None)[0].tem_novidade);
    }

    #[test]
    fn fresh_install_registers_build() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let mut fases = Vec::new();
        let v = install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |f, _, _| fases.push(f), None, &cfg.join("bk"), 0).unwrap();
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
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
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
        let err = install_build(&cfg, LARP_ID, &no_digest, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap_err();
        assert!(err.contains("conferir"), "{err}");
        assert!(Config::load(&cfg).builds.is_empty());
    }

    #[test]
    fn game_opened_during_download_aborts_install() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let err = install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| true, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap_err();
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
        assert_eq!(install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap(), "4.5.1");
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
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |f, _, _| fases.push(f), None, &cfg.join("bk"), 0).unwrap();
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
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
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
        assert!(!check_updates(&cfg, &fetch_ok, None)[0].tem_novidade);
        // tag que não está na lista (build própria/mais nova)
        std::fs::write(l.root.join("BUILD.txt"), "built, tag v2027.01.01-amd-9.9, commit x\n").unwrap();
        assert!(!check_updates(&cfg, &fetch_ok, None)[0].tem_novidade);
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
        let v = install_build(&cfg, REVICTORY_ID, &fetch_by_repo, &fake_exe_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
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
            let mut e = BuildEntry::new(old.clone(), s);
            e.canal = Canal::MaisNova;
            c.builds.insert(REVICTORY_ID.into(), e);
            c.save(&cfg).unwrap();
        }
        let ups = check_updates(&cfg, &fetch_by_repo, None);
        let up = ups.iter().find(|u| u.id == REVICTORY_ID).unwrap();
        assert!(up.tem_novidade);
        assert_eq!(up.nova, "3.6");
        install_build(&cfg, REVICTORY_ID, &fetch_by_repo, &fake_exe_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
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
        let v = install_build(&cfg, CNF_ID, &fetch, &fake_cnf_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
        assert_eq!(v, "1.2.3-amd.2");
        let e = &Config::load(&cfg).builds[CNF_ID];
        assert!(e.path.join("bin/launch.ps1").is_file());
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == CNF_ID).unwrap();
        assert!(card.instalada);
        assert_eq!(card.versao, "1.2.3-amd.2");
        assert_eq!(card.aviso, None);
        assert!(card.recomendada);
        assert_eq!(card.presets, vec![Preset::SeriesS, Preset::SeriesX, Preset::Pc]);
        let larp = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert_eq!(larp.presets, vec![Preset::SeriesS, Preset::SeriesX]);
        assert_eq!(larp.aviso, None);
    }

    fn fake_bogdy_download(_url: &str, dest: &Path, _sha: &str, total: u64, p: &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError> {
        use std::io::Write;
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dest).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        // Como o zip real: tudo na raiz, sem pasta por cima.
        for n in ["victory-amd.exe", "scripts/PLAY_AMD.ps1", "scripts/default-settings.ini", "fsr/amd_fidelityfx_loader_dx12.dll"] {
            z.start_file(n, o).unwrap();
            z.write_all(b"x").unwrap();
        }
        z.finish().unwrap();
        p(total, total);
        Ok(())
    }

    #[test]
    fn bogdy_zip_installs_and_card_is_experimental() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let fetch = |_: &str| github::parse_releases(include_str!("../tests/fixtures/releases-bogdy.json"));
        let v = install_build(&cfg, "bogdy", &fetch, &fake_bogdy_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
        assert_eq!(v, "1.3.0");
        let e = &Config::load(&cfg).builds["bogdy"];
        assert_eq!(e.path, d.path().join("builds").join("bogdy-1.3.0"));
        assert!(e.path.join("scripts/PLAY_AMD.ps1").is_file());
        assert_eq!(install::installed_tag(&e.path).as_deref(), Some("v1.3.0"));
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == "bogdy").unwrap();
        assert!(card.instalada);
        assert_eq!(card.nome, "Victory Bogdy");
        assert_eq!(card.versao, "1.3.0");
        assert_eq!(card.presets, vec![Preset::SeriesS, Preset::SeriesX]);
        assert!(card.aviso.as_deref().is_some_and(|a| a.starts_with("Experimental")));
        assert!(!card.reseta_shaders);
    }

    #[test]
    fn bogdy_zip_without_the_script_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let fetch = |_: &str| github::parse_releases(include_str!("../tests/fixtures/releases-bogdy.json"));
        // Um zip de outra build (larp) no lugar: nada fica instalado.
        let err = install_build(&cfg, "bogdy", &fetch, &fake_cnf_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0);
        assert!(err.is_err());
        assert!(!d.path().join("builds/bogdy-1.3.0").exists());
        assert!(!Config::load(&cfg).builds.contains_key("bogdy"));
    }

    #[test]
    fn darner_fresh_install_registers() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        let fetch = |_: &str| github::parse_releases(include_str!("../tests/fixtures/releases-darner.json"));
        let v = install_build(&cfg, DARNER_ID, &fetch, &fake_exe_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
        assert_eq!(v, "2026.12.04.01");
        let e = &Config::load(&cfg).builds[DARNER_ID];
        assert!(e.path.join("darner.exe").is_file());
        assert!(e.path.ends_with("darner-2026.12.04.01"));
    }

    #[test]
    fn resetar_shaders_apaga_so_pipelines_e_shaders() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(&d.path().join("builds"), None);
        for f in ["cache/pipelines/a", "cache/shaders/b", "cache/images/c", "data/7952987A/saves/S0"] {
            let p = l.root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        adopt_existing(&cfg, std::slice::from_ref(&l));
        with_builds_dir(&cfg, &d.path().join("builds"));
        assert!(resetar_shaders(&cfg, LARP_ID, &|| true).is_err());
        assert!(l.root.join("cache/pipelines/a").is_file());
        resetar_shaders(&cfg, LARP_ID, &|| false).unwrap();
        assert!(!l.root.join("cache/pipelines").exists());
        assert!(!l.root.join("cache/shaders").exists());
        assert!(l.root.join("cache/images/c").is_file());
        assert!(l.root.join("data/7952987A/saves/S0").is_file());
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert!(card.reseta_shaders);
        assert!(!card.shaders_prontos);
    }

    /// Revisão I1: a pasta adotada (fora da pasta de builds) nunca perde nada.
    #[test]
    fn resetar_shaders_recusa_pasta_adotada() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let l = fake_larp(&d.path().join("minha"), None);
        std::fs::create_dir_all(l.root.join("cache/pipelines")).unwrap();
        std::fs::write(l.root.join("cache/pipelines/a"), "x").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&l));
        with_builds_dir(&cfg, &d.path().join("builds"));
        assert!(resetar_shaders(&cfg, LARP_ID, &|| false).is_err());
        assert!(l.root.join("cache/pipelines/a").is_file());
        let card = build_state(&cfg, sys(), &[]).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert!(!card.reseta_shaders);
    }

    /// Revisão C1: trocar de canal nunca escreve na pasta adotada, mesmo registrada em `versoes`.
    #[test]
    fn troca_de_canal_nao_escreve_na_pasta_adotada() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let z = d.path().join("z45.zip");
        std::fs::write(&z, zip_bytes(TAG_45)).unwrap();
        let adotada = install::install_larp(&z, &d.path().join("minha").join("larp-amd-4.5"), None).unwrap();
        std::fs::create_dir_all(adotada.root.join("data/7952987A/saves")).unwrap();
        std::fs::write(adotada.root.join("data/7952987A/saves/S0"), "original").unwrap();
        adopt_existing(&cfg, std::slice::from_ref(&adotada));
        with_builds_dir(&cfg, &d.path().join("builds"));
        // Mais nova (sem lista): baixa a 4.5.1 para a pasta de builds.
        set_canal(&cfg, LARP_ID, Canal::MaisNova, &|| false).unwrap();
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
        let p451 = Config::load(&cfg).builds[LARP_ID].path.clone();
        std::fs::write(p451.join("data/7952987A/saves/S0"), "jogado na 4.5.1").unwrap();
        // De volta à Estável (4.5): não pode reaproveitar a pasta adotada.
        set_canal(&cfg, LARP_ID, Canal::Estavel, &|| false).unwrap();
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, Some(&lista(TAG_45)), &cfg.join("bk"), 0).unwrap();
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_ne!(e.path, adotada.root);
        assert!(e.path.starts_with(d.path().join("builds")));
        assert_eq!(std::fs::read_to_string(adotada.root.join("data/7952987A/saves/S0")).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(e.path.join("data/7952987A/saves/S0")).unwrap(), "jogado na 4.5.1");
    }

    /// Revisão C2: duas tags com o mesmo número de versão não apagam a pasta ativa.
    #[test]
    fn mesma_versao_com_outra_tag_nao_apaga_pasta_ativa() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let p = com_451(&cfg, &d.path().join("builds"));
        std::fs::create_dir_all(p.join("data/7952987A/saves")).unwrap();
        std::fs::write(p.join("data/7952987A/saves/S0"), "meu").unwrap();
        // A lista aponta "amd-4.5.1" (outra tag, mesma versão "4.5.1").
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, Some(&lista("amd-4.5.1")), &cfg.join("bk"), 0).unwrap();
        assert_eq!(std::fs::read_to_string(p.join("data/7952987A/saves/S0")).unwrap(), "meu");
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_ne!(e.path, p);
        assert_eq!(std::fs::read_to_string(e.path.join("data/7952987A/saves/S0")).unwrap(), "meu");
    }

    /// Revisão I2: Estável sem lista nenhuma não leva a build instalada para a versão não testada.
    #[test]
    fn estavel_sem_lista_nao_atualiza_instalada() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        with_builds_dir(&cfg, &d.path().join("builds"));
        install_build(&cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, Some(&lista(TAG_45)), &cfg.join("bk"), 0).unwrap();
        assert!(!check_updates(&cfg, &fetch_ok, None)[0].tem_novidade);
        // Na Mais nova, sim.
        set_canal(&cfg, LARP_ID, Canal::MaisNova, &|| false).unwrap();
        assert!(check_updates(&cfg, &fetch_ok, None)[0].tem_novidade);
    }

    // ---------- canais (Estável / Mais nova) ----------

    const TAG_45: &str = "v2026.12.06-amd-4.5";
    const TAG_451: &str = "v2026.12.06-amd-4.5.1";

    fn lista(tag: &str) -> Lista {
        let mut builds = std::collections::BTreeMap::new();
        builds.insert(
            LARP_ID.to_string(),
            Estavel { tag: tag.into(), asset: "larp-amd-fix-4.5.zip".into(), sha256: "ab".into(), tamanho: 1, recompila: false },
        );
        Lista { serie: 1, builds }
    }

    fn rels() -> Vec<Release> {
        github::parse_releases(RELEASES).unwrap()
    }

    /// Instala a 4.5.1 (mais nova da fixture) pelo canal Mais nova; devolve a pasta.
    fn com_451(cfg: &Path, builds: &Path) -> PathBuf {
        with_builds_dir(cfg, builds);
        install_build(cfg, LARP_ID, &fetch_ok, &fake_download, &|| false, &mut |_, _, _| {}, None, &cfg.join("bk"), 0).unwrap();
        Config::load(cfg).builds[LARP_ID].path.clone()
    }

    #[test]
    fn estavel_aponta_para_versao_da_lista() {
        let a = alvo(Canal::Estavel, LARP_ID, Some(&lista(TAG_45)), &rels()).unwrap();
        assert_eq!(a.tag, TAG_45);
        assert_eq!(a.versao, "4.5");
        assert!(a.estavel);
        assert_eq!(a.sha256, "ab");
        assert_eq!(a.url, format!("https://github.com/iceboerg00/larp-amd/releases/download/{TAG_45}/larp-amd-fix-4.5.zip"));
    }

    #[test]
    fn mais_nova_ignora_lista() {
        let a = alvo(Canal::MaisNova, LARP_ID, Some(&lista(TAG_45)), &rels()).unwrap();
        assert_eq!(a.tag, TAG_451);
        assert!(!a.estavel);
    }

    #[test]
    fn instalada_fora_da_pagina_e_mais_velha() {
        let r = rels();
        assert!(is_newer(&r, TAG_451, Some("v1.2.4-amd")));
        assert!(is_newer(&r, TAG_451, Some(TAG_45)));
        assert!(!is_newer(&r, TAG_451, Some(TAG_451)));
        assert!(!is_newer(&r, TAG_451, None));
        assert!(!is_newer(&[], TAG_451, Some("v1.2.4-amd")));
    }

    #[test]
    fn sem_lista_estavel_age_como_mais_nova() {
        assert_eq!(alvo(Canal::Estavel, LARP_ID, None, &rels()).unwrap().tag, TAG_451);
        assert!(alvo(Canal::Estavel, LARP_ID, None, &[]).is_none());
    }

    #[test]
    fn estavel_mais_velha_que_ativa_e_voltar() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        com_451(&cfg, &d.path().join("builds"));
        let up = &check_updates(&cfg, &fetch_ok, Some(&lista(TAG_45)))[0];
        assert!(up.tem_novidade);
        assert!(up.voltar);
        assert_eq!(up.nova, "4.5");
        assert_eq!(up.estavel.as_deref(), Some("4.5"));
        assert_eq!(up.mais_nova.as_deref(), Some("4.5.1"));
        // Na estável certa: nada a fazer.
        assert!(!check_updates(&cfg, &fetch_ok, Some(&lista(TAG_451)))[0].tem_novidade);
    }

    #[test]
    fn trocar_para_versao_ja_instalada_nao_baixa() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let p451 = com_451(&cfg, &d.path().join("builds"));
        // a 4.5 já está numa pasta registrada, com um save velho
        let p45 = d.path().join("builds").join("larp-amd-4.5");
        install::install_larp(&{
            let z = d.path().join("z45.zip");
            std::fs::write(&z, zip_bytes(TAG_45)).unwrap();
            z
        }, &p45, None)
        .unwrap();
        std::fs::create_dir_all(p45.join("data/7952987A/saves")).unwrap();
        std::fs::write(p45.join("data/7952987A/saves/S0"), "velho").unwrap();
        std::fs::create_dir_all(p451.join("data/7952987A/saves")).unwrap();
        std::fs::write(p451.join("data/7952987A/saves/S0"), "novo").unwrap();
        let nao_baixa = |_: &str, _: &Path, _: &str, _: u64, _: &mut dyn FnMut(u64, u64)| -> Result<(), DownloadError> {
            panic!("não devia baixar")
        };
        let v = install_build(&cfg, LARP_ID, &fetch_ok, &nao_baixa, &|| false, &mut |_, _, _| {}, Some(&lista(TAG_45)), &cfg.join("bk"), 0).unwrap();
        assert_eq!(v, "4.5");
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_eq!(e.path, p45);
        assert_eq!(std::fs::read_to_string(p45.join("data/7952987A/saves/S0")).unwrap(), "novo");
        assert_eq!(e.versoes[TAG_451], p451);
        assert_eq!(e.versoes[TAG_45], p45);
    }

    /// 4.5.1 ativa (com save "novo") e a 4.5 já instalada numa pasta registrada (save "velho").
    fn com_45_e_451(d: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let cfg = d.join("cfg");
        let p451 = com_451(&cfg, &d.join("builds"));
        let p45 = d.join("builds").join("larp-amd-4.5");
        let z = d.join("z45.zip");
        std::fs::write(&z, zip_bytes(TAG_45)).unwrap();
        install::install_larp(&z, &p45, None).unwrap();
        std::fs::create_dir_all(p45.join("data/7952987A/saves")).unwrap();
        std::fs::write(p45.join("data/7952987A/saves/S0"), "velho").unwrap();
        std::fs::create_dir_all(p451.join("data/7952987A/saves")).unwrap();
        std::fs::write(p451.join("data/7952987A/saves/S0"), "novo").unwrap();
        let mut c = Config::load(&cfg);
        c.builds.get_mut(LARP_ID).unwrap().versoes.insert(TAG_45.into(), p45.clone());
        c.save(&cfg).unwrap();
        (cfg, p45, p451)
    }

    #[test]
    fn trocar_versao_no_pc_e_local_e_leva_o_save() {
        let d = tempfile::tempdir().unwrap();
        let (cfg, p45, p451) = com_45_e_451(d.path());
        let l = lista(TAG_45);
        assert!(trocar_versao(&cfg, LARP_ID, Canal::Estavel, &rels(), Some(&l), &|| false, &cfg.join("bk"), 0).unwrap());
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_eq!((e.canal, &e.path), (Canal::Estavel, &p45));
        assert_eq!(std::fs::read_to_string(p45.join("data/7952987A/saves/S0")).unwrap(), "novo");
        // E de volta para a mais nova, também sem rede.
        std::fs::write(p45.join("data/7952987A/saves/S0"), "jogado na 4.5").unwrap();
        assert!(trocar_versao(&cfg, LARP_ID, Canal::MaisNova, &rels(), Some(&l), &|| false, &cfg.join("bk"), 0).unwrap());
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert_eq!((e.canal, &e.path), (Canal::MaisNova, &p451));
        assert_eq!(std::fs::read_to_string(p451.join("data/7952987A/saves/S0")).unwrap(), "jogado na 4.5");
    }

    #[test]
    fn trocar_versao_que_nao_esta_no_pc_pede_download() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let p451 = com_451(&cfg, &d.path().join("builds"));
        let l = lista(TAG_45);
        assert!(!trocar_versao(&cfg, LARP_ID, Canal::Estavel, &rels(), Some(&l), &|| false, &cfg.join("bk"), 0).unwrap());
        let e = &Config::load(&cfg).builds[LARP_ID];
        // O canal fica gravado; a pasta só muda depois do download.
        assert_eq!((e.canal, &e.path), (Canal::Estavel, &p451));
        // Sem as versões do GitHub (ainda não consultadas) a mais nova não é conhecida: também baixa.
        assert!(!trocar_versao(&cfg, LARP_ID, Canal::MaisNova, &[], Some(&l), &|| false, &cfg.join("bk"), 0).unwrap());
    }

    #[test]
    fn trocar_versao_ja_ativa_e_jogo_aberto() {
        let d = tempfile::tempdir().unwrap();
        let (cfg, _, p451) = com_45_e_451(d.path());
        let l = lista(TAG_45);
        assert!(trocar_versao(&cfg, LARP_ID, Canal::MaisNova, &rels(), Some(&l), &|| false, &cfg.join("bk"), 0).unwrap());
        assert_eq!(Config::load(&cfg).builds[LARP_ID].path, p451);
        assert!(trocar_versao(&cfg, LARP_ID, Canal::Estavel, &rels(), Some(&l), &|| true, &cfg.join("bk"), 0).is_err());
        assert_eq!(Config::load(&cfg).builds[LARP_ID].canal, Canal::MaisNova);
    }

    #[test]
    fn pasta_registrada_sumiu_baixa_de_novo() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        com_451(&cfg, &d.path().join("builds"));
        {
            let mut c = Config::load(&cfg);
            let fantasma = d.path().join("sumiu");
            c.builds.get_mut(LARP_ID).unwrap().versoes.insert(TAG_45.into(), fantasma);
            c.save(&cfg).unwrap();
        }
        let baixou = std::cell::Cell::new(false);
        let baixa = |u: &str, dest: &Path, s: &str, t: u64, p: &mut dyn FnMut(u64, u64)| {
            baixou.set(true);
            fake_download(u, dest, s, t, p)
        };
        install_build(&cfg, LARP_ID, &fetch_ok, &baixa, &|| false, &mut |_, _, _| {}, Some(&lista(TAG_45)), &cfg.join("bk"), 0).unwrap();
        assert!(baixou.get());
        let e = &Config::load(&cfg).builds[LARP_ID];
        assert!(e.path.is_dir());
        assert_eq!(e.versoes[TAG_45], e.path);
    }

    #[test]
    fn set_canal_com_jogo_aberto_recusa() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        com_451(&cfg, &d.path().join("builds"));
        assert!(set_canal(&cfg, LARP_ID, Canal::MaisNova, &|| true).is_err());
        assert_eq!(Config::load(&cfg).builds[LARP_ID].canal, Canal::Estavel);
        set_canal(&cfg, LARP_ID, Canal::MaisNova, &|| false).unwrap();
        assert_eq!(Config::load(&cfg).builds[LARP_ID].canal, Canal::MaisNova);
    }

    #[test]
    fn install_registra_versao_baixada() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let p = com_451(&cfg, &d.path().join("builds"));
        assert_eq!(Config::load(&cfg).builds[LARP_ID].versoes[TAG_451], p);
    }

    #[test]
    fn card_mostra_canal_e_versoes() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        com_451(&cfg, &d.path().join("builds"));
        let ups = check_updates(&cfg, &fetch_ok, Some(&lista(TAG_45)));
        let card = build_state(&cfg, sys(), &ups).builds.into_iter().find(|b| b.id == LARP_ID).unwrap();
        assert_eq!(card.canal, Canal::Estavel);
        assert_eq!(card.estavel.as_deref(), Some("4.5"));
        assert_eq!(card.mais_nova.as_deref(), Some("4.5.1"));
        assert!(card.voltar);
        assert_eq!(card.nova_versao.as_deref(), Some("4.5"));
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

    /// Duas builds (larp-amd e CNF) com um save cada; devolve as pastas de saves.
    fn duas_builds(d: &Path, cfg: &Path) -> (PathBuf, PathBuf) {
        let l = fake_larp(&d.join("l"), None);
        let c = fake_larp(&d.join("c"), None);
        let mut conf = Config::load(cfg);
        conf.builds.insert(LARP_ID.into(), BuildEntry::new(l.root.clone(), UserSettings::nosso_melhor_larp()));
        conf.builds.insert(CNF_ID.into(), BuildEntry::new(c.root.clone(), UserSettings::nosso_melhor_larp()));
        conf.save(cfg).unwrap();
        let sl = l.root.join("data/7952987A/saves");
        let sc = c.root.join("data/7952987A/saves");
        for (s, txt) in [(&sl, "larp"), (&sc, "cnf")] {
            std::fs::create_dir_all(s.join("0009000000000001")).unwrap();
            std::fs::write(s.join("0009000000000001/S"), txt).unwrap();
        }
        (sl, sc)
    }

    fn ler(s: &Path) -> String {
        std::fs::read_to_string(s.join("0009000000000001/S")).unwrap()
    }

    #[test]
    fn save_unico_leva_o_save_da_ultima_build_jogada() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let bk = d.path().join("bk");
        let (sl, sc) = duas_builds(d.path(), &cfg);
        set_save_unico(&cfg, true).unwrap();
        marcar_jogada(&cfg, CNF_ID).unwrap();
        // Jogou na CNF; agora abre o larp-amd: ele recebe o save da CNF e o dele vai para backup.
        let veio = save_unico_antes_de_jogar(&cfg, LARP_ID, &bk, 10, &|| false).unwrap();
        assert_eq!(veio.as_deref(), Some(CNF_ID));
        assert_eq!(ler(&sl), "cnf");
        assert_eq!(ler(&sc), "cnf");
        let b = crate::saves::list_backups(&bk, LARP_ID);
        assert_eq!(b.len(), 1);
        assert_eq!(ler(&bk.join(LARP_ID).join(&b[0].nome)), "larp");
        // Jogou no larp-amd: a CNF recebe o progresso de lá.
        std::fs::write(sl.join("0009000000000001/S"), "progresso").unwrap();
        save_unico_antes_de_jogar(&cfg, CNF_ID, &bk, 20, &|| false).unwrap();
        assert_eq!(ler(&sc), "progresso");
        // A mesma build de novo: nada muda e nada de backup novo.
        assert_eq!(save_unico_antes_de_jogar(&cfg, CNF_ID, &bk, 30, &|| false).unwrap(), None);
        assert_eq!(crate::saves::list_backups(&bk, CNF_ID).len(), 1);
    }

    #[test]
    fn save_unico_desligado_ou_com_jogo_aberto_nao_mexe() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let bk = d.path().join("bk");
        let (sl, _) = duas_builds(d.path(), &cfg);
        marcar_jogada(&cfg, CNF_ID).unwrap();
        assert!(save_unico_antes_de_jogar(&cfg, LARP_ID, &bk, 10, &|| true).is_err());
        assert_eq!(ler(&sl), "larp");
        set_save_unico(&cfg, false).unwrap();
        marcar_jogada(&cfg, CNF_ID).unwrap();
        assert_eq!(save_unico_antes_de_jogar(&cfg, LARP_ID, &bk, 10, &|| false).unwrap(), None);
        assert_eq!(ler(&sl), "larp");
        assert!(!bk.exists());
    }

    #[test]
    fn save_unico_sem_registro_pega_o_mais_novo() {
        let d = tempfile::tempdir().unwrap();
        let cfg = d.path().join("cfg");
        let bk = d.path().join("bk");
        let (sl, sc) = duas_builds(d.path(), &cfg);
        assert!(Config::load(&cfg).save_unico, "ligado por padrão");
        let velho = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(sl.join("0009000000000001/S")).unwrap().set_modified(velho).unwrap();
        // Sem registro: o larp-amd (mais velho) recebe o da CNF (mais novo)...
        assert_eq!(save_unico_antes_de_jogar(&cfg, LARP_ID, &bk, 10, &|| false).unwrap().as_deref(), Some(CNF_ID));
        assert_eq!(ler(&sl), "cnf");
        // ...e restaurar um backup pela tela Saves faz dele o save que segue.
        let nome = crate::saves::list_backups(&bk, LARP_ID)[0].nome.clone();
        restore_saves(&cfg, LARP_ID, &bk, &nome, 20, &|| false).unwrap();
        save_unico_antes_de_jogar(&cfg, CNF_ID, &bk, 30, &|| false).unwrap();
        assert_eq!(ler(&sc), "larp");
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
