import { esc } from '../labels.js';

/**
 * Tela "Atualizações": cada build com a versão instalada e a mais nova do GitHub.
 * `updates` = resultado de check_updates (vazio = sem conexão). `onInstall(id)` instala/atualiza;
 * `onRefresh()` consulta de novo.
 */
export function renderUpdates(el, state, updates, { flamingo, onInstall, onRefresh, onAuto, onCheckFlamingo }) {
  const rows = state.builds
    .map((b) => {
      const up = updates.find((u) => u.id === b.id);
      let status;
      let action = '';
      if (!up) {
        status = b.instalada ? `Instalada: ${esc(b.versao)}` : 'Não instalada';
      } else if (!b.instalada) {
        status = `Disponível: ${esc(up.nova)} (${up.tamanho_mb} MB)`;
        action = `<button class="btn-ghost" data-install="${esc(b.id)}">Instalar</button>`;
      } else if (up.tem_novidade) {
        status = `Instalada: ${esc(b.versao)} · nova: <strong>${esc(up.nova)}</strong>`;
        action = `<button class="btn-ghost" data-install="${esc(b.id)}">Atualizar</button>`;
      } else {
        status = `Em dia: ${esc(b.versao)}`;
      }
      return `<div class="upd-row">
          <div class="upd-info">
            <span class="set-name">${esc(b.nome)}</span>
            <span class="set-hint">${status}</span>
            ${up && up.tem_novidade && b.instalada ? `<span class="upd-news">${esc(up.titulo)}. ${esc(up.resumo)}</span>` : ''}
            <div class="progress" data-progress-for="${esc(b.id)}" hidden>
              <div class="progress-track"><div class="progress-fill"></div></div>
              <span class="progress-text"></span>
            </div>
          </div>
          ${action}
        </div>`;
    })
    .join('');

  el.innerHTML = `
    <section class="page settings">
      <header class="settings-head">
        <div>
          <h1 class="page-title">Atualizações</h1>
          <p class="page-lead">${
            updates.length
              ? flamingo.auto
                ? 'Builds e o Flamingo se atualizam sozinhos sempre que o jogo estiver fechado.'
                : 'Versões publicadas no GitHub de cada build. Nada é atualizado sem você clicar.'
              : 'Sem conexão com o GitHub agora. Tente de novo mais tarde.'
          }</p>
        </div>
        <button class="btn-ghost" data-action="refresh">Procurar de novo</button>
      </header>
      <div class="set-row">
        <div class="set-label"><span class="set-name">Atualizar sozinho</span>
          <span class="set-hint">Ao abrir o Flamingo e quando o jogo fecha. Nunca com o jogo aberto.</span></div>
        <label class="toggle"><input type="checkbox" data-action="auto" ${flamingo.auto ? 'checked' : ''} /><span>${flamingo.auto ? 'Ligado' : 'Desligado'}</span></label>
      </div>
      <div class="upd-row">
        <div class="upd-info">
          <span class="set-name">Flamingo</span>
          <span class="set-hint">Versão ${esc(flamingo.versao)}</span>
        </div>
        <button class="btn-ghost" data-action="check-flamingo">Verificar atualizações</button>
      </div>
      ${rows}
    </section>`;

  el.querySelector('[data-action="refresh"]').addEventListener('click', onRefresh);
  const auto = el.querySelector('[data-action="auto"]');
  auto.addEventListener('change', () => {
    auto.nextElementSibling.textContent = auto.checked ? 'Ligado' : 'Desligado';
    onAuto(auto.checked);
  });
  const check = el.querySelector('[data-action="check-flamingo"]');
  check.addEventListener('click', async () => {
    check.disabled = true;
    check.textContent = 'Verificando…';
    try {
      await onCheckFlamingo();
    } finally {
      check.disabled = false;
      check.textContent = 'Verificar atualizações';
    }
  });
  el.querySelectorAll('[data-install]').forEach((b) =>
    b.addEventListener('click', async () => {
      b.disabled = true;
      try {
        await onInstall(b.dataset.install);
      } finally {
        b.disabled = false;
      }
    }),
  );
}
