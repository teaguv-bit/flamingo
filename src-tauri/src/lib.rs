pub mod app;
pub mod builds;
pub mod catalog;
pub mod config;
pub mod controller;
pub mod selfupdate;
pub mod download;
pub mod estaveis;
pub mod github;
pub mod ini;
pub mod install;
pub mod launch;
pub mod model;
pub mod saves;
pub mod session;
pub mod system;

use model::{Preset, UserSettings};
use std::path::PathBuf;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager};

/// Detectar o PC custa ~1 s (PowerShell); faz uma vez por execução.
static SYSTEM: OnceLock<system::SystemInfo> = OnceLock::new();

/// Resultado da última consulta ao GitHub (feita uma vez ao abrir, ou ao pedir de novo).
static UPDATES: std::sync::Mutex<Vec<app::UpdateInfo>> = std::sync::Mutex::new(Vec::new());

fn system_info() -> system::SystemInfo {
    SYSTEM.get_or_init(system::detect).clone()
}

#[tauri::command]
async fn get_state() -> app::AppState {
    let dir = config::config_dir();
    app::build_state(&dir, system_info(), &UPDATES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Versões do GitHub já consultadas, por repositório: a troca de versão usa estas, sem rede.
static RELEASES: Mutex<BTreeMap<String, Vec<github::Release>>> = Mutex::new(BTreeMap::new());

/// Consulta o GitHub e guarda o resultado para a troca de versão.
fn fetch_guardando(repo: &str) -> Result<Vec<github::Release>, String> {
    let r = github::fetch_releases(repo)?;
    RELEASES.lock().unwrap_or_else(|e| e.into_inner()).insert(repo.to_owned(), r.clone());
    Ok(r)
}

/// Só o que já foi consultado (nada de rede).
fn fetch_guardado(repo: &str) -> Result<Vec<github::Release>, String> {
    RELEASES.lock().unwrap_or_else(|e| e.into_inner()).get(repo).cloned().ok_or_else(|| "ainda não consultado".into())
}

/// A lista de estáveis guardada neste PC (sem rede), só se a assinatura conferir.
fn estaveis_guardada() -> Option<estaveis::Lista> {
    estaveis::carregar(&config::config_dir(), &|_| Err("sem rede".into()), &selfupdate::CHAVE)
}

#[derive(serde::Serialize)]
struct Troca {
    /// A versão escolhida já está ativa; false: precisa baixar (install_build).
    pronta: bool,
    updates: Vec<app::UpdateInfo>,
}

/// O seletor de versão: troca na hora quando a versão já está no PC, sem consultar a internet.
#[tauri::command]
async fn trocar_versao(id: String, canal: config::Canal) -> Result<Troca, String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dir = config::config_dir();
        let lista = estaveis_guardada();
        let repo = catalog::by_id(&id).map(|s| s.repo).unwrap_or_default();
        let releases = fetch_guardado(repo).unwrap_or_default();
        let pronta =
            app::trocar_versao(&dir, &id, canal, &releases, lista.as_ref(), &launch::game_running, &backups_dir(), now_secs())?;
        let updates = app::check_updates(&dir, &fetch_guardado, lista.as_ref());
        *UPDATES.lock().unwrap_or_else(|e| e.into_inner()) = updates.clone();
        Ok(Troca { pronta, updates })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Consulta o GitHub (uma vez ao abrir, ou quando o usuário pede). Sem rede: lista vazia.
#[tauri::command]
async fn check_updates() -> Vec<app::UpdateInfo> {
    let list = tauri::async_runtime::spawn_blocking(|| {
        let lista = estaveis_agora();
        app::check_updates(&config::config_dir(), &fetch_guardando, lista.as_ref())
    })
    .await
    .unwrap_or_default();
    *UPDATES.lock().unwrap_or_else(|e| e.into_inner()) = list.clone();
    list
}

/// Instala ou atualiza a build. Progresso no evento `install-progress` { id, fase, feito, total }.
#[tauri::command]
async fn install_build(window: tauri::WebviewWindow, id: String) -> Result<String, String> {
    if launch::game_running() {
        return Err("O jogo já está aberto.".into());
    }
    let guard = app::begin_install().ok_or("Já tem uma instalação em andamento.")?;
    let handle = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        // Um aviso por fase e por ponto percentual (o cache tem centenas de milhares de arquivos).
        let mut last = None;
        let mut progress = |fase: app::Fase, feito: u64, total: u64| {
            let pct = if total > 0 { feito * 100 / total } else { 0 };
            if last != Some((fase, pct)) {
                last = Some((fase, pct));
                let _ = handle.emit(
                    "install-progress",
                    serde_json::json!({ "id": id, "fase": fase, "feito": feito, "total": total }),
                );
            }
        };
        let lista = estaveis_agora();
        app::install_build(
            &config::config_dir(),
            &id,
            &fetch_guardando,
            &download::download,
            &launch::game_running,
            &mut progress,
            lista.as_ref(),
            &backups_dir(),
            now_secs(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A lista de estáveis (do GitHub, ou a guardada neste PC), só se a assinatura conferir.
fn estaveis_agora() -> Option<estaveis::Lista> {
    estaveis::carregar(&config::config_dir(), &estaveis::baixar_raw, &selfupdate::CHAVE)
}

#[tauri::command]
fn resetar_shaders(id: String) -> Result<(), String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    app::resetar_shaders(&config::config_dir(), &id, &launch::game_running)
}

#[tauri::command]
async fn adopt_existing() -> Vec<String> {
    if config::modo_teste() {
        return vec![];
    }
    app::adopt_existing(&config::config_dir(), &builds::larp::find_existing())
}

#[tauri::command]
async fn set_game_dir(path: PathBuf) -> Result<builds::larp::ScarlettResult, String> {
    if launch::game_running() {
        return Err("O jogo já está aberto.".into());
    }
    app::set_game_dir(&config::config_dir(), &path)
}

#[tauri::command]
async fn save_settings(id: String, settings: UserSettings) -> Result<(), String> {
    app::save_settings(&config::config_dir(), &id, settings)
}

#[tauri::command]
async fn reset_settings(id: String) -> Result<UserSettings, String> {
    app::reset_settings(&config::config_dir(), &id)
}

#[tauri::command]
async fn play(window: tauri::WebviewWindow, id: String, preset: Preset) -> Result<u32, String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    let dir = config::config_dir();
    let (install, _) = app::build_install(&dir, &id).ok_or("Essa build não está instalada.")?;
    // Um save só: esta build recebe o save da última jogada (backup dos daqui antes).
    app::save_unico_antes_de_jogar(&dir, &id, &backups_dir(), now_secs(), &launch::game_running)?;
    let cfg = config::Config::load(&dir);
    // Só consulta o controle se a escolha depender dele (Automático), e só para builds que usam.
    let conectado = match (cfg.controles.icones, install.kind()) {
        (controller::Icones::Automatico, builds::Kind::Revictory | builds::Kind::Darner | builds::Kind::Clancy | builds::Kind::MiniXs | builds::Kind::Vodka) => {
            controller::detect().map(|c| c.tipo)
        }
        _ => None,
    };
    let escolha = controller::escolha(&cfg.controles, conectado);
    let (mut child, log) =
        launch::play(&install, preset, cfg.game_dir.as_deref(), &escolha, &launch::game_running)
            .map_err(|e| e.to_string())?;
    let pid = child.id();
    // A janela some enquanto o jogo roda (não gasta placa de vídeo nem processador) e volta depois.
    let _ = window.emit("game-started", ());
    let _ = window.hide();
    let handle = window.app_handle().clone();
    let started = std::time::Instant::now();
    std::thread::spawn(move || {
        let mut stderr = String::new();
        if let Some(mut err) = child.stderr.take() {
            use std::io::Read;
            let mut bytes = Vec::new();
            let _ = err.read_to_end(&mut bytes);
            stderr = String::from_utf8_lossy(&bytes).into_owned();
        }
        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        let erro = if code == 0 {
            None
        } else if let Some(log) = &log {
            std::fs::read(log).ok().and_then(|b| launch::error_from_log(&String::from_utf8_lossy(&b)))
        } else {
            launch::error_message(&stderr)
        };
        if let Some(w) = handle.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
        let _ = handle.emit(
            "game-exited",
            serde_json::json!({ "code": code, "erro": erro, "segundos": started.elapsed().as_secs() }),
        );
    });
    Ok(pid)
}

/// Consulta o Windows (~1 s), fora da thread da janela.
#[tauri::command]
async fn detect_controller() -> Option<controller::Controller> {
    tauri::async_runtime::spawn_blocking(controller::detect).await.ok().flatten()
}

#[tauri::command]
async fn get_controles() -> controller::Controles {
    config::Config::load(&config::config_dir()).controles
}

#[tauri::command]
async fn save_controles(controles: controller::Controles) -> Result<(), String> {
    app::save_controles(&config::config_dir(), controles)
}

/// Versão do Flamingo em uso (tela Atualizações).
#[tauri::command]
fn versao_flamingo() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn get_auto_atualizar() -> bool {
    config::Config::load(&config::config_dir()).auto_atualizar
}

#[tauri::command]
fn get_save_unico() -> bool {
    config::Config::load(&config::config_dir()).save_unico
}

#[tauri::command]
fn set_save_unico(ligado: bool) -> Result<(), String> {
    app::set_save_unico(&config::config_dir(), ligado)
}

#[tauri::command]
fn set_auto_atualizar(ligado: bool) -> Result<(), String> {
    app::set_auto_atualizar(&config::config_dir(), ligado)
}

/// Confere o GitHub do Flamingo; com versão nova e o jogo fechado, baixa, confere a assinatura,
/// troca o exe e reabre o Flamingo.
#[tauri::command]
async fn atualizar_flamingo(app: tauri::AppHandle, auto: bool) -> Result<selfupdate::Resultado, String> {
    let r = tauri::async_runtime::spawn_blocking(move || {
        // Ninguém instala build enquanto o Flamingo se troca (e vice-versa).
        let Some(_guard) = app::begin_install() else {
            return Ok::<_, String>(selfupdate::Resultado::Espera(String::new()));
        };
        let dir = config::config_dir();
        // No automático, uma versão que já foi tentada não é baixada de novo (evita laço de reabrir).
        let pular = if auto { config::Config::load(&dir).ultima_tentativa } else { None };
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let releases = github::fetch_releases(selfupdate::REPO)
            .map_err(|_| "Não foi possível verificar agora. Confira a internet e tente de novo.".to_string())?;
        let ocupado = launch::game_running_or_unknown();
        let pasta = config::config_dir().join("atualizacao");
        let baixar = |a: &github::Asset| -> Result<Vec<u8>, String> {
            let sha = a.sha256.as_deref().ok_or("A versão nova ainda não está pronta no GitHub.")?;
            let dest = pasta.join(&a.name);
            let _ = std::fs::remove_file(&dest);
            download::download(&a.url, &dest, sha, a.size, &mut |_, _| {}).map_err(|e| e.to_string())?;
            let bytes = std::fs::read(&dest).map_err(|e| e.to_string());
            let _ = std::fs::remove_file(&dest);
            bytes
        };
        let r = selfupdate::atualizar(
            &exe,
            env!("CARGO_PKG_VERSION"),
            &releases,
            ocupado,
            pular.as_deref(),
            &selfupdate::CHAVE,
            &baixar,
        )?;
        if let selfupdate::Resultado::Trocado(v) = &r {
            let _ = app::set_ultima_tentativa(&dir, v);
        }
        Ok(r)
    })
    .await
    .map_err(|e| e.to_string())??;
    if let selfupdate::Resultado::Trocado(_) = &r {
        // Reabre o exe novo com os mesmos argumentos (ex.: --teste) e fecha este.
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn();
        }
        app.exit(0);
    }
    Ok(r)
}

/// O save de teste fica no config.json de quem testa (nunca no exe). Sem ele, o botão não aparece.
fn save_de_teste() -> PathBuf {
    config::Config::load(&config::config_dir()).save_de_teste.unwrap_or_default()
}

fn backups_dir() -> PathBuf {
    config::config_dir().join("backups")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[tauri::command]
async fn saves_info(id: String) -> Result<app::SavesInfo, String> {
    app::saves_info(&config::config_dir(), &id, &backups_dir(), &save_de_teste())
}

#[tauri::command]
async fn backup_saves(id: String) -> Result<String, String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    app::backup_saves(&config::config_dir(), &id, &backups_dir(), now_secs())
}

#[tauri::command]
async fn restore_saves(id: String, nome: String) -> Result<(), String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    app::restore_saves(&config::config_dir(), &id, &backups_dir(), &nome, now_secs(), &launch::game_running)
}

#[tauri::command]
async fn load_test_save(id: String) -> Result<(), String> {
    if app::is_installing() {
        return Err("Espere a instalação terminar.".into());
    }
    let dock = &save_de_teste();
    app::load_test_save(&config::config_dir(), &id, &backups_dir(), dock, now_secs(), &launch::game_running)
}

/// Abre no Explorer: "jogo" (pasta do jogo), "logs" ou "build" da build selecionada.
#[tauri::command]
async fn open_path(kind: String, id: Option<String>) -> Result<(), String> {
    let dir = config::config_dir();
    let cfg = config::Config::load(&dir);
    let id_for_logs = id.clone().or(cfg.selected.clone());
    let build = id_for_logs.clone().and_then(|i| cfg.builds.get(&i).map(|e| e.path.clone()));
    let path = match kind.as_str() {
        "jogo" => cfg.game_dir.clone(),
        "logs" => build.and_then(|b| {
            let id = id_for_logs.clone()?;
            app::detect(&id, &b).map(|i| i.logs_dir())
        }),
        "build" => build,
        // A pasta de saves (criada se a build ainda não foi jogada) e a de backups.
        "saves" => id_for_logs.as_deref().and_then(|i| app::build_install(&dir, i)).map(|(inst, _)| {
            let p = inst.saves_dir();
            let _ = std::fs::create_dir_all(&p);
            p
        }),
        "backups" => id_for_logs.as_deref().map(|i| {
            let p = backups_dir().join(i);
            let _ = std::fs::create_dir_all(&p);
            p
        }),
        _ => None,
    }
    .filter(|p| p.exists())
    .ok_or("Pasta não encontrada.")?;
    launch::system_cmd("explorer.exe").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|_| {
            // Sobra da última atualização do Flamingo (o exe antigo, já fora de uso).
            if let Ok(exe) = std::env::current_exe() {
                selfupdate::limpar(&exe);
            }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_state,
            check_updates,
            install_build,
            adopt_existing,
            set_game_dir,
            save_settings,
            reset_settings,
            play,
            saves_info,
            detect_controller,
            get_controles,
            save_controles,
            versao_flamingo,
            get_auto_atualizar,
            set_auto_atualizar,
            get_save_unico,
            set_save_unico,
            atualizar_flamingo,
            trocar_versao,
            resetar_shaders,
            backup_saves,
            restore_saves,
            load_test_save,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
