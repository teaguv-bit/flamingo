import { flamingoSvg, icon } from './art.js';
import { BUILD_HINT, esc, shortHardware } from '../labels.js';

/**
 * Barra lateral. `active` = { kind: 'build' | 'settings', id }.
 * `onSelect({ kind, id })` é chamado ao clicar numa build ou em Configurações.
 */
export function renderSidebar(el, state, onSelect, active) {
  const builds = state.builds
    .map(
      (b) => `
      <button class="nav-build${active.kind === 'build' && active.id === b.id ? ' is-active' : ''}" data-kind="build" data-id="${esc(b.id)}">
        <span class="nav-build-mark">${esc(b.nome.slice(0, 1).toUpperCase())}</span>
        <span class="nav-build-text">
          <span class="nav-build-name">${esc(b.nome)}</span>
          ${b.recomendada ? '<span class="pill pill-pink">Recomendada</span>' : `<span class="nav-sub">${[BUILD_HINT[b.id], b.instalada ? esc(b.versao) : 'não instalada'].filter(Boolean).join(' · ')}</span>`}
        </span>
      </button>`,
    )
    .join('');

  const soon = (name, label) => `
      <div class="nav-item is-disabled" aria-disabled="true">${icon(name)}<span>${label}</span><span class="nav-soon">em breve</span></div>`;

  const news = state.builds.filter((b) => b.instalada && b.nova_versao).length;
  const s = state.system;
  const pc = [shortHardware(s.gpu), shortHardware(s.cpu), s.ram_gb ? `${s.ram_gb} GB` : '']
    .filter(Boolean)
    .map(esc)
    .join(', ');

  el.innerHTML = `
    <div class="brand">${flamingoSvg('brand-bird')}<span class="brand-name">Flamingo</span></div>
    <div class="nav-group">
      <h2 class="nav-heading">Builds</h2>
      ${builds || '<p class="nav-empty">Nenhuma build instalada</p>'}
    </div>
    <nav class="nav-group nav-links">
      <button class="nav-item${active.kind === 'settings' ? ' is-active' : ''}" data-kind="settings" ${state.builds.some((b) => b.instalada) ? '' : 'disabled'}>${icon('config')}<span>Configurações</span></button>
      <button class="nav-item${active.kind === 'controls' ? ' is-active' : ''}" data-kind="controls">${icon('controle')}<span>Controles</span></button>
      <button class="nav-item${active.kind === 'saves' ? ' is-active' : ''}" data-kind="saves">${icon('saves')}<span>Saves</span></button>
      <button class="nav-item${active.kind === 'updates' ? ' is-active' : ''}" data-kind="updates">${icon('atualizacoes')}<span>Atualizações</span>${
        news ? `<span class="nav-badge">${news}</span>` : ''
      }</button>
    </nav>
    <div class="pc">
      <p class="pc-line" title="${esc(s.gpu)}">${pc || 'Detectando o PC…'}</p>
      <p class="pc-line">${s.controle ? `${esc(s.controle)} <span class="ok-mark">conectado</span>` : 'Nenhum controle conectado'}</p>
    </div>`;

  el.querySelectorAll('[data-kind]').forEach((btn) =>
    btn.addEventListener('click', () => {
      const kind = btn.dataset.kind;
      const id = btn.dataset.id ?? active.id;
      onSelect({ kind, id });
    }),
  );
}
