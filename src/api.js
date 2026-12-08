// O único lugar que conversa com o núcleo (Rust) do Flamingo.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';

export const getState = () => invoke('get_state');
export const adoptExisting = () => invoke('adopt_existing');
export const setGameDir = (path) => invoke('set_game_dir', { path });
export const saveSettings = (id, settings) => invoke('save_settings', { id, settings });
export const resetSettings = (id) => invoke('reset_settings', { id });
/** preset: 'padrao' | 'series_s' | 'series_x' */
export const play = (id, preset) => invoke('play', { id, preset });
/** kind: 'jogo' | 'logs' | 'build' */
export const openPath = (kind, id) => invoke('open_path', { kind, id });
export const onGameStarted = (cb) => listen('game-started', () => cb());
export const onGameExited = (cb) => listen('game-exited', (e) => cb(e.payload));
export const pickFolder = () => open({ directory: true, title: 'Escolha a pasta do jogo (onde está o gta6.exe)' });
export const checkUpdates = () => invoke('check_updates');
/** Instala ou atualiza; o progresso chega por onInstallProgress. */
export const installBuild = (id) => invoke('install_build', { id });
export const onInstallProgress = (cb) => listen('install-progress', (e) => cb(e.payload));
export const savesInfo = (id) => invoke('saves_info', { id });
export const backupSaves = (id) => invoke('backup_saves', { id });
export const restoreSaves = (id, nome) => invoke('restore_saves', { id, nome });
export const loadTestSave = (id) => invoke('load_test_save', { id });
export const detectController = () => invoke('detect_controller');
export const getControles = () => invoke('get_controles');
export const saveControles = (controles) => invoke('save_controles', { controles });
export const versaoFlamingo = () => invoke('versao_flamingo');
export const getAutoAtualizar = () => invoke('get_auto_atualizar');
export const setAutoAtualizar = (ligado) => invoke('set_auto_atualizar', { ligado });
export const atualizarFlamingo = (auto) => invoke('atualizar_flamingo', { auto });
export const trocarVersao = (id, canal) => invoke('trocar_versao', { id, canal });
export const resetarShaders = (id) => invoke('resetar_shaders', { id });
