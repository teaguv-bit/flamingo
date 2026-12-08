import { icon, sceneSvg } from './art.js';
import { DARNER_PRESET, DARNER_PRESET_HINT, esc, FPS, LEVEL5, minutesLabel, RESOLUTION, usesOurPadrao } from '../labels.js';
import { wirePlayButton } from '../anim.js';

/**
 * Tela da build. `onPlay(preset)` devolve uma Promise (resolve = jogo iniciando, rejeita = mensagem).
 * `onOpenSettings()` abre Configurações; `onOpenPath(kind)` abre 'jogo' ou 'logs' no Explorer.
 */
export function renderBuild(el, card, system, { onPlay, onOpenSettings, onOpenPath, onInstall, onCanal, onResetShaders, installing = null }) {
  const mine = installing === card.id;
  const st = card.settings;
  const amd = system.gpu_vendor === 'amd';
  const geracao = !amd ? 'Só em placas AMD' : st.geracao_quadros ? 'Ligada (2x)' : 'Desligada';
  const ses = card.ultima_sessao;
  const hasSession = ses.fps_real != null || ses.minutos != null;
  const fps =
    ses.fps_real == null
      ? '—'
      : `${Math.round(ses.fps_real)}${ses.fps_tela != null ? ` (${Math.round(ses.fps_tela)} com geração)` : ''}`;

  el.innerHTML = `
    <section class="hero">
      ${sceneSvg()}
      <div class="hero-shade"></div>
      <div class="hero-title">
        <h1 class="build-name">${esc(card.nome)} <span class="build-version">${esc(card.versao)}</span></h1>
        <div class="tags">
          ${card.instalada ? '<span class="pill pill-ok">Instalada</span>' : '<span class="pill pill-muted">Não instalada</span>'}
          ${card.instalada ? (card.shaders_prontos ? '<span class="pill pill-ok">Shaders prontos</span>' : '<span class="pill pill-muted">Shaders preparados na primeira partida</span>') : ''}
          ${card.aviso ? '<span class="pill pill-warn">Experimental</span>' : ''}
          ${card.instalada ? versionPill() : ''}
          ${card.instalada && card.nova_versao ? `<span class="pill pill-warn">${card.voltar ? 'Estável' : 'Nova versão'} ${esc(card.nova_versao)}</span>` : ''}
        </div>
      </div>
    </section>

    <section class="content">
      ${card.instalada ? playColumn() : installColumn()}
      <div class="col-info">
        ${card.instalada && card.nova_versao ? newsPanel() : ''}
        ${card.instalada ? sessionPanel() : ''}
        <div class="panel">
          <h2 class="panel-title">Atalhos</h2>
          <div class="shortcuts">
            <button class="shortcut" data-open="jogo">${icon('pasta')}<span>Pasta do jogo</span></button>
            ${card.instalada ? `<button class="shortcut" data-open="logs">${icon('logs')}<span>Abrir logs</span></button>` : ''}
          </div>
          ${card.instalada && card.reseta_shaders ? `<button class="link" data-reset-shaders ${installing != null ? 'disabled' : ''}>Recompilar shaders</button>
          <p class="news-note">Apaga os shaders desta versão; a próxima partida compila tudo de novo (demora). Saves ficam.</p>` : ''}
        </div>
      </div>
    </section>`;

  function versionPill() {
    if (!card.estavel) return '<span class="pill pill-muted">Sem versão estável ainda</span>';
    return card.versao === card.estavel
      ? '<span class="pill pill-ok">Estável</span>'
      : '<span class="pill pill-warn">Não testada</span>';
  }

  function canalSwitch() {
    if (!card.estavel) return '';
    const off = installing != null ? 'disabled' : '';
    const opt = (canal, rotulo) =>
      `<option value="${canal}" ${card.canal === canal ? 'selected' : ''}>${rotulo}</option>`;
    return `<label class="canal">
        <span class="canal-label">Versão</span>
        <span class="canal-box">
          <select data-canal ${off}>
            ${opt('estavel', `Estável · ${esc(card.estavel)}`)}
            ${opt('mais_nova', `Mais nova · ${esc(card.mais_nova ?? '?')} (não testada)`)}
          </select>
        </span>
      </label>`;
  }

  function installColumn() {
    const size = card.download_mb ? `${card.download_mb} MB` : 'O download';
    return `<div class="col-play">
        <button class="play-main" data-install ${installing != null ? 'disabled' : ''}>
          <span class="play-sweep"></span>
          <span class="play-label">${icon('atualizacoes')}<span class="play-text">Instalar ${esc(card.nome)}${card.nova_versao ? ` ${esc(card.nova_versao)}` : ''}</span></span>
        </button>
        <p class="play-hint">${size} · baixa do GitHub oficial da build e confere o arquivo antes de instalar.</p>
        ${progressBar()}
        <div class="panel">
          <h2 class="panel-title">Depois de instalar</h2>
          <p class="empty">Os botões de jogar aparecem aqui, já com as nossas melhores configurações. A primeira partida prepara os gráficos (shaders) e pode levar até 45 min.</p>
        </div>
      </div>`;
  }

  function newsPanel() {
    if (card.voltar) {
      return `<div class="panel panel-news">
        <h2 class="panel-title">Versão estável</h2>
        <p class="news-text">A versão testada desta build é a ${esc(card.nova_versao)}.</p>
        <button class="btn-ghost" data-install ${installing != null ? 'disabled' : ''}>Trocar para ${esc(card.nova_versao)}</button>
        <p class="news-note">Seus saves vão junto (com backup).</p>
        ${progressBar()}
      </div>`;
    }
    return `<div class="panel panel-news">
        <h2 class="panel-title">Novidades</h2>
        <p class="news-text">${esc(card.novidades ?? '')}</p>
        <button class="btn-ghost" data-install ${installing != null ? 'disabled' : ''}>Atualizar para ${esc(card.nova_versao)}</button>
        <p class="news-note">Seus saves, configurações e shaders são mantidos.</p>
        ${progressBar()}
      </div>`;
  }

  function progressBar() {
    return `<div class="progress" data-progress-for="${esc(card.id)}" ${mine ? '' : 'hidden'}>
        <div class="progress-track"><div class="progress-fill"></div></div>
        <span class="progress-text"></span>
      </div>`;
  }

  function sessionPanel() {
    return `<div class="panel">
          <h2 class="panel-title">Última sessão</h2>
          ${
            hasSession
              ? `<dl class="kv">
                  <dt>FPS médio</dt><dd>${fps}</dd>
                  <dt>Tempo jogado</dt><dd>${minutesLabel(ses.minutos)}</dd>
                  <dt>Travamentos</dt><dd class="${ses.travou ? 'is-warn' : 'is-ok'}">${ses.travou ? 'travou' : 'nenhum'}</dd>
                </dl>`
              : '<p class="empty">Jogue uma vez para ver aqui.</p>'
          }
        </div>`;
  }

  function playColumn() {
    const can = card.instalada && installing == null ? '' : 'disabled';
    const darner = card.id === 'darner';
    const SUB = {
      series_s: ['Series S', 'como no console'],
      series_x: ['Series X', 'mais bonito, mais pesado'],
    };
    const hasPadrao = card.presets.includes('padrao');
    const main = hasPadrao ? 'padrao' : card.presets[0];
    const mainText = !hasPadrao ? `Jogar · ${SUB[main][0]}` : darner ? 'Jogar · Predefinição do Darner' : 'Jogar · Padrão';
    const mainHint = !hasPadrao
      ? 'Como no console, de fábrica'
      : darner
        ? `${DARNER_PRESET[st.predefinicao_darner]}: ${DARNER_PRESET_HINT[st.predefinicao_darner]}`
        : 'Nossas melhores configurações testadas';
    const subs = card.presets.filter((p) => p !== main);
    const summary = usesOurPadrao(card.id)
      ? `<dl class="kv">
            <dt>Gráficos</dt><dd>${LEVEL5[st.graficos]}</dd>
            <dt>Resolução</dt><dd>${RESOLUTION[st.resolucao]}</dd>
            <dt>Limite de FPS</dt><dd>${FPS[st.fps]}</dd>
            <dt>Geração de quadros</dt><dd>${geracao}</dd>
          </dl>`
      : darner
        ? `<dl class="kv"><dt>Predefinição</dt><dd>${DARNER_PRESET[st.predefinicao_darner]}</dd></dl>`
        : '<p class="empty">Gráficos de fábrica do console escolhido.</p>';
    return `<div class="col-play">
        ${canalSwitch()}
        ${card.aviso ? `<p class="build-warn">${esc(card.aviso)}</p>` : ''}
        <button class="play-main" data-preset="${main}" ${can}>
          <span class="play-sweep"></span>
          <span class="play-label">${icon('play')}<span class="play-text">${mainText}</span></span>
        </button>
        <p class="play-hint">${esc(mainHint)}</p>
        ${
          subs.length
            ? `<div class="play-alt">${subs
                .map(
                  (p) => `<button class="play-sub" data-preset="${p}" ${can}>
            <span class="play-sub-name">${icon('play')}<span class="play-text">${SUB[p][0]}</span></span>
            <span class="play-sub-hint">${SUB[p][1]}</span>
          </button>`,
                )
                .join('')}</div>`
            : ''
        }

        <div class="panel">
          <h2 class="panel-title">Vai iniciar com</h2>
          ${summary}
          <button class="link" data-action="settings">Alterar em Configurações</button>
        </div>
      </div>`;
  }

  el.querySelector('[data-action="settings"]')?.addEventListener('click', onOpenSettings);
  el.querySelectorAll('[data-install]').forEach((b) =>
    b.addEventListener('click', async () => {
      el.querySelectorAll('[data-install]').forEach((x) => (x.disabled = true));
      try {
        await onInstall(card.id);
      } finally {
        el.querySelectorAll('[data-install]').forEach((x) => (x.disabled = false));
      }
    }),
  );
  el.querySelectorAll('[data-open]').forEach((b) => b.addEventListener('click', () => onOpenPath(b.dataset.open)));
  const canalSel = el.querySelector('select[data-canal]');
  canalSel?.addEventListener('change', () => {
    if (canalSel.value === card.canal) return;
    canalSel.disabled = true;
    onCanal(canalSel.value);
  });
  // Dois cliques: o primeiro só pede confirmação.
  const reset = el.querySelector('[data-reset-shaders]');
  let armado = null;
  reset?.addEventListener('click', async () => {
    if (!armado) {
      reset.textContent = 'Clique de novo para confirmar';
      armado = setTimeout(() => {
        armado = null;
        reset.textContent = 'Recompilar shaders';
      }, 4000);
      return;
    }
    clearTimeout(armado);
    armado = null;
    reset.disabled = true;
    await onResetShaders();
  });

  const buttons = [...el.querySelectorAll('[data-preset]')];
  buttons.forEach((btn) => {
    wirePlayButton(btn, async () => {
      buttons.forEach((b) => (b.disabled = true));
      try {
        await onPlay(btn.dataset.preset);
      } finally {
        buttons.forEach((b) => (b.disabled = !card.instalada));
      }
    });
  });
}
