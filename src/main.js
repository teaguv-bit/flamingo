import '@fontsource/limelight/400.css';
import '@fontsource/instrument-sans/400.css';
import '@fontsource/instrument-sans/500.css';
import '@fontsource/instrument-sans/600.css';
import '@fontsource/instrument-sans/700.css';
import './styles.css';
import { getCurrentWindow } from '@tauri-apps/api/window';
import * as api from './api.js';
import { gsap } from 'gsap';
import { renderSidebar } from './views/sidebar.js';
import { renderBuild } from './views/build.js';
import { renderSettings } from './views/settings.js';
import { renderFirstRun } from './views/firstrun.js';
import { renderUpdates } from './views/updates.js';
import { renderSaves } from './views/saves.js';
import { renderControls } from './views/controls.js';
import { icon } from './views/art.js';
import { crossFade, drift, intro, toastIn } from './anim.js';

const sidebarEl = document.querySelector('#sidebar');
const mainEl = document.querySelector('#main');
const toastEl = document.querySelector('#toast');

let state = null;
let updates = [];
let installing = null;
let active = { kind: 'build', id: null };

// Janela sem borda do Windows: os dois botões no canto.
const win = getCurrentWindow();
document.querySelector('#win-min').innerHTML = icon('min');
document.querySelector('#win-close').innerHTML = icon('close');
document.querySelector('#win-min').addEventListener('click', () => win.minimize());
document.querySelector('#win-close').addEventListener('click', () => win.close());

let toastTimer;
export function showToast(text, kind = 'info', ms = 9000) {
  toastEl.textContent = text;
  toastEl.className = `toast toast-${kind}`;
  toastEl.hidden = false;
  toastIn(toastEl);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toastEl.hidden = true), ms);
}

async function loadState() {
  state = await api.getState();
  if (!state.builds.some((b) => b.instalada)) {
    await api.adoptExisting();
    state = await api.getState();
  }
  if (!active.id || !state.builds.some((b) => b.id === active.id)) {
    active.id = state.selected ?? state.builds[0]?.id ?? null;
  }
}

function drawSidebar() {
  renderSidebar(sidebarEl, state, onSelect, active);
}

function drawMain() {
  const card = state.builds.find((b) => b.id === active.id);
  if (active.kind === 'controls') {
    drawControls();
    return;
  }
  if (active.kind === 'saves') {
    drawSaves();
    return;
  }
  if (active.kind === 'updates') {
    drawUpdates();
    return;
  }
  if (active.kind === 'settings' && card && card.instalada) {
    renderSettings(mainEl, card, state.system, {
      onChange: (settings) => saveSettings(card, settings),
      onReset: async () => {
        try {
          const best = await api.resetSettings(card.id);
          card.settings = best;
          showToast('Voltamos ao nosso melhor', 'info', 2500);
          return best;
        } catch (e) {
          showToast(String(e), 'error');
          return null;
        }
      },
    });
    return;
  }
  if (!card) {
    mainEl.innerHTML = `<section class="page"><h1 class="page-title">Nenhuma build instalada</h1>
      <p class="page-lead">A instalação automática chega na próxima versão do Flamingo.</p></section>`;
    return;
  }
  renderBuild(mainEl, card, state.system, {
    onPlay: (preset) => play(card.id, preset),
    onOpenSettings: () => onSelect({ kind: 'settings', id: card.id }),
    onOpenPath: (kind) => api.openPath(kind, card.id).catch((e) => showToast(String(e), 'error')),
    onInstall: install,
    onCanal: (canal) => trocarCanal(card.id, canal),
    onResetShaders: async () => {
      try {
        await api.resetarShaders(card.id);
        showToast('Shaders apagados. A próxima partida compila tudo de novo.', 'info', 8000);
        await loadState();
      } catch (e) {
        showToast(String(e), 'error', 10000);
      }
      if (active.kind === 'build') drawMain();
    },
    installing,
  });
  drift();
}

async function saveSettings(card, settings) {
  try {
    await api.saveSettings(card.id, settings);
    card.settings = settings;
    showToast('Salvo', 'info', 1800);
  } catch (e) {
    showToast(`Não foi possível salvar: ${e}`, 'error');
  }
}

function onSelect(next) {
  if (next.kind === active.kind && next.id === active.id) return;
  active = next;
  drawSidebar();
  crossFade(mainEl, drawMain);
}

// ---------- controles ----------
let controller; // undefined = ainda procurando
async function drawControls(refresh = false) {
  const controles = await api.getControles();
  if (active.kind !== 'controls') return;
  const draw = () =>
    renderControls(mainEl, controles, controller, {
      onChange: async (c) => {
        try {
          await api.saveControles(c);
          showToast('Salvo', 'info', 1800);
        } catch (e) {
          showToast(`Não foi possível salvar: ${e}`, 'error');
        }
      },
      onRefresh: () => drawControls(true),
    });
  if (refresh) controller = undefined;
  draw();
  if (controller === undefined) {
    controller = await api.detectController().catch(() => null);
    if (active.kind === 'controls') draw();
  }
}

// ---------- saves ----------
async function drawSaves() {
  const infos = {};
  await Promise.all(
    state.builds
      .filter((b) => b.instalada)
      .map(async (b) => {
        infos[b.id] = await api.savesInfo(b.id).catch(() => null);
      }),
  );
  if (active.kind !== 'saves') return;
  renderSaves(mainEl, state.builds, infos, {
    onOpen: (kind, id) => api.openPath(kind, id).catch((e) => showToast(String(e), 'error')),
    onBackup: async (id) => {
      try {
        await api.backupSaves(id);
        showToast('Backup feito', 'info', 2500);
        drawSaves();
      } catch (e) {
        showToast(String(e), 'error');
      }
    },
    onRestore: async (id, nome) => {
      try {
        await api.restoreSaves(id, nome);
        showToast('Saves restaurados. Os anteriores estão num backup automático.', 'info', 6000);
        drawSaves();
      } catch (e) {
        showToast(String(e), 'error');
      }
    },
    onTestSave: async (id) => {
      try {
        await api.loadTestSave(id);
        showToast('Save de teste do cais carregado. Os saves anteriores estão num backup automático.', 'info', 6000);
        drawSaves();
      } catch (e) {
        showToast(String(e), 'error');
      }
    },
  });
}

// ---------- instalar / atualizar ----------
const FASES = { baixando: 'Baixando', instalando: 'Instalando…', copiando: 'Trazendo o cache da versão anterior', pronto: 'Pronto' };

api.onInstallProgress(({ id, fase, feito, total }) => {
  document.querySelectorAll(`[data-progress-for="${id}"]`).forEach((p) => {
    p.hidden = false;
    const contado = fase === 'baixando' || fase === 'copiando';
    const pct = contado ? (total ? Math.floor((feito * 100) / total) : 0) : 100;
    p.querySelector('.progress-fill').style.width = `${pct}%`;
    let texto = FASES[fase];
    if (fase === 'baixando') texto = `${FASES[fase]} ${pct}% · ${Math.round(feito / 1048576)} de ${Math.round(total / 1048576)} MB`;
    if (fase === 'copiando') texto = `${FASES[fase]} ${pct}%`;
    p.querySelector('.progress-text').textContent = texto;
  });
});

/** Grava o canal e já deixa a build na versão dele (troca de pasta ou download). */
async function trocarCanal(id, canal) {
  try {
    await api.setCanal(id, canal);
    updates = await api.checkUpdates();
    await loadState();
    if (state.builds.find((b) => b.id === id)?.nova_versao) await install(id);
    else if (active.kind === 'build') drawMain();
  } catch (e) {
    showToast(String(e), 'error', 12000);
    if (active.kind === 'build') drawMain();
  }
}

async function install(id) {
  if (installing) return;
  installing = id;
  document.querySelectorAll('[data-preset]').forEach((b) => (b.disabled = true));
  try {
    const versao = await api.installBuild(id);
    const nome = state.builds.find((b) => b.id === id)?.nome ?? id;
    updates = await api.checkUpdates();
    await loadState();
    active = { kind: 'build', id };
    drawSidebar();
    crossFade(mainEl, drawMain);
    showToast(`${nome} ${versao} instalada. A primeira partida prepara os gráficos e pode levar até 45 min.`, 'info', 12000);
  } catch (e) {
    showToast(String(e), 'error', 20000);
    document.querySelectorAll(`[data-progress-for="${id}"]`).forEach((p) => (p.hidden = true));
  } finally {
    installing = null;
    if (active.kind === 'build') drawMain();
  }
}

// ---------- atualizações automáticas ----------
let autoRodando = false;
/** Com "Atualizar sozinho" ligado: builds instaladas com versão nova e depois o próprio Flamingo. */
async function autoAtualizar() {
  if (autoRodando || installing) return;
  autoRodando = true;
  try {
    await refreshUpdates();
    if (!(await api.getAutoAtualizar())) return;
    for (const b of state.builds.filter((x) => x.instalada && x.nova_versao)) await install(b.id);
    const r = await api.atualizarFlamingo(true).catch(() => null);
    if (r?.estado === 'espera') showToast(`Flamingo ${r.versao} será instalado quando o jogo fechar.`, 'info', 8000);
  } finally {
    autoRodando = false;
  }
}

async function drawUpdates() {
  const [versao, auto] = await Promise.all([api.versaoFlamingo(), api.getAutoAtualizar()]);
  if (active.kind !== 'updates') return;
  renderUpdates(mainEl, state, updates, {
    flamingo: { versao, auto },
    onInstall: install,
    onRefresh: refreshUpdates,
    onAuto: async (ligado) => {
      try {
        await api.setAutoAtualizar(ligado);
        showToast(ligado ? 'Atualizar sozinho: ligado' : 'Atualizar sozinho: desligado', 'info', 2500);
      } catch (e) {
        showToast(`Não foi possível salvar: ${e}`, 'error');
      }
    },
    onCheckFlamingo: async () => {
      try {
        const r = await api.atualizarFlamingo(false);
        if (r.estado === 'em_dia') showToast(`O Flamingo está atualizado (${versao}).`, 'info', 4000);
        else if (r.estado === 'espera') showToast(`Flamingo ${r.versao} será instalado quando o jogo fechar.`, 'info', 8000);
        // 'trocado': o Flamingo reabre sozinho na versão nova.
      } catch (e) {
        showToast(String(e), 'error', 12000);
      }
    },
  });
}

async function refreshUpdates() {
  updates = await api.checkUpdates();
  await loadState();
  drawSidebar();
  if (!installing) drawMain();
}

async function play(id, preset) {
  try {
    await api.play(id, preset);
    showToast('Jogo iniciando — a primeira vez pode levar até 45 min preparando os gráficos (shaders)', 'info', 15000);
  } catch (e) {
    showToast(String(e), 'error');
  }
}

// Jogo aberto: tudo parado (a janela também some); volta quando o jogo fecha.
api.onGameStarted(() => gsap.globalTimeline.pause());
api.onGameExited(async ({ code, erro, segundos }) => {
  gsap.globalTimeline.resume();
  await loadState();
  if (active.kind === 'build') drawMain();
  // Fechou com erro logo no começo: o jogo nem abriu. Mostra o motivo em vez de não dizer nada.
  if (code !== 0 && segundos < 120) {
    showToast(`O jogo não abriu${erro ? `: ${erro}` : ` (código ${code})`}. Os detalhes estão em Atalhos, Abrir logs.`, 'error', 30000);
  }
  // O jogo fechou: hora de instalar o que estava esperando.
  autoAtualizar();
});

function showApp() {
  document.body.classList.remove('is-welcome');
  drawSidebar();
  drawMain();
  intro();
}

async function start() {
  state = await api.getState();
  if (state.game_dir) {
    await loadState();
    showApp();
    autoAtualizar();
    return;
  }
  // Primeira vez: adota o que já estiver instalado e pede (ou confirma) a pasta do jogo.
  await api.adoptExisting();
  state = await api.getState();
  document.body.classList.add('is-welcome');
  renderFirstRun(mainEl, state, {
    onPick: () => api.pickFolder(),
    onConfirm: (path) => api.setGameDir(path),
    onDone: async () => {
      await loadState();
      crossFade(mainEl, showApp);
      autoAtualizar();
    },
  });
  drift();
}

start().catch((e) => showToast(`Não foi possível carregar o Flamingo: ${e}`, 'error', 60000));
