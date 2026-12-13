import { esc } from '../labels.js';
import { slideIndicator } from '../anim.js';

const ICONES = { automatico: 'Automático', playstation: 'PlayStation', xbox: 'Xbox', teclado: 'Teclado e mouse' };

/**
 * Tela "Controles" (vale para todas as builds). `controller` = controle detectado ou null
 * (undefined enquanto procura). `onChange(controles)` salva; `onRefresh()` procura de novo.
 */
export function renderControls(el, controles, controller, { onChange, onRefresh }) {
  let c = { ...controles };
  const found =
    controller === undefined
      ? 'Procurando…'
      : controller
        ? `${esc(controller.nome)} conectado`
        : 'Nenhum controle encontrado. Conecte por cabo ou Bluetooth e clique em Procurar de novo.';

  el.innerHTML = `
    <section class="page settings">
      <header class="settings-head">
        <div>
          <h1 class="page-title">Controles</h1>
          <p class="page-lead">${found}</p>
        </div>
        <button class="btn-ghost" data-action="refresh">Procurar de novo</button>
      </header>
      <h2 class="set-group">Ícones dos botões</h2>
      <div class="set-row">
        <div class="set-label"><span class="set-name">Ícones no jogo</span>
          <span class="set-hint">Automático mostra os do PlayStation quando um controle PlayStation estiver conectado</span></div>
        <div class="seg" role="radiogroup" aria-label="Ícones no jogo" data-key="icones">
          <span class="seg-indicator" aria-hidden="true"></span>
          ${Object.entries(ICONES)
            .map(([v, t]) => `<button role="radio" class="seg-opt" data-value="${v}" aria-checked="${c.icones === v}">${t}</button>`)
            .join('')}
        </div>
      </div>
      <h2 class="set-group">Mouse</h2>
      <div class="set-row">
        <div class="set-label"><span class="set-name">Sensibilidade</span>
          <span class="set-hint">100% é o padrão da build</span></div>
        <div class="sens">
          <input type="range" min="50" max="200" step="10" value="${c.sens_mouse}" aria-label="Sensibilidade do mouse" />
          <output>${c.sens_mouse}%</output>
        </div>
      </div>
      <p class="set-note">Valem no ReVictory, no Darner, na Clancy, no MiniXS e no VODKA (o Darner não tem ícones de teclado; na Clancy a sensibilidade fica no menu dela). No larp-amd e no CNF o próprio jogo escolhe os ícones, e a sensibilidade se ajusta nas opções do jogo.</p>
    </section>`;

  const seg = el.querySelector('.seg');
  const place = (animate) => slideIndicator(seg.querySelector('.seg-indicator'), seg.querySelector('[aria-checked="true"]'), animate);
  requestAnimationFrame(() => place(false));
  seg.addEventListener('click', (e) => {
    const b = e.target.closest('.seg-opt');
    if (!b || b.getAttribute('aria-checked') === 'true') return;
    c = { ...c, icones: b.dataset.value };
    seg.querySelectorAll('.seg-opt').forEach((x) => x.setAttribute('aria-checked', String(x === b)));
    place(true);
    onChange(c);
  });
  const range = el.querySelector('input[type="range"]');
  const out = el.querySelector('output');
  range.addEventListener('input', () => (out.textContent = `${range.value}%`));
  range.addEventListener('change', () => {
    c = { ...c, sens_mouse: Number(range.value) };
    onChange(c);
  });
  el.querySelector('[data-action="refresh"]').addEventListener('click', onRefresh);
}
