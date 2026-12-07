import { DARNER_PRESET, esc, FPS, FSR, LEVEL5, MODE, RESOLUTION, TEXTURES, usesOurPadrao } from '../labels.js';
import { slideIndicator } from '../anim.js';

const DARNER_ROWS = [
  { group: 'Predefinição do Darner' },
  { key: 'predefinicao_darner', label: 'Predefinição', hint: 'Ultra desempenho é a mais leve; Máximo, a mais pesada', options: DARNER_PRESET },
  { group: 'Janela' },
  { key: 'modo', label: 'Modo', options: MODE },
];
const CONSOLE_ROWS = [{ group: 'Janela' }, { key: 'modo', label: 'Modo', options: MODE }];

const ROWS = [
  { group: 'Imagem' },
  { key: 'graficos', label: 'Gráficos', hint: 'sombras, reflexos, distância de detalhe… tudo junto', options: LEVEL5 },
  { key: 'sombras', label: 'Sombras', hint: 'opcional: muda só as sombras', options: LEVEL5 },
  { key: 'texturas', label: 'Texturas', options: TEXTURES },
  { key: 'resolucao', label: 'Resolução', hint: 'tamanho da imagem que o jogo gera', options: RESOLUTION },
  { key: 'fsr', label: 'Qualidade do FSR', hint: 'mais qualidade = menos FPS', options: FSR },
  { group: 'Fluidez' },
  { key: 'fps', label: 'Limite de FPS', options: FPS },
  { key: 'geracao_quadros', label: 'Geração de quadros', hint: 'dobra o FPS na tela', options: { false: 'Desligada', true: 'Ligada' }, amdOnly: true },
  { group: 'Janela' },
  { key: 'modo', label: 'Modo', options: MODE },
];

/**
 * Tela de Configurações da build (valem para o botão "Jogar · Padrão").
 * `onChange(settings)` salva; `onReset()` devolve (Promise) as configurações do nosso melhor.
 */
export function renderSettings(el, card, system, { onChange, onReset }) {
  let settings = { ...card.settings };
  const ours = usesOurPadrao(card.id);
  const rows = ours ? ROWS : card.id === 'darner' ? DARNER_ROWS : CONSOLE_ROWS;
  const lead = ours
    ? 'Valem para o botão Jogar · Padrão; Series S e Series X usam as do próprio jogo.'
    : card.id === 'darner'
      ? 'A predefinição vale para o botão principal; o modo de janela vale para todos.'
      : 'Essa build joga como no console; aqui só o modo de janela.';
  const amd = system.gpu_vendor === 'amd';

  const row = (r) => {
    if (r.group) return `<h2 class="set-group">${r.group}</h2>`;
    const control =
      r.amdOnly && !amd
        ? '<span class="set-na">Só em placas AMD</span>'
        : `<div class="seg" role="radiogroup" aria-label="${esc(r.label)}" data-key="${r.key}">
            <span class="seg-indicator" aria-hidden="true"></span>
            ${Object.entries(r.options)
              .map(
                ([value, text]) =>
                  `<button role="radio" class="seg-opt" data-value="${value}" aria-checked="${String(settings[r.key]) === value}">${text}</button>`,
              )
              .join('')}
          </div>`;
    return `<div class="set-row">
        <div class="set-label"><span class="set-name">${r.label}</span>${r.hint ? `<span class="set-hint">${r.hint}</span>` : ''}</div>
        ${control}
      </div>`;
  };

  el.innerHTML = `
    <section class="page settings">
      <header class="settings-head">
        <div>
          <h1 class="page-title">Configurações</h1>
          <p class="page-lead">${esc(card.nome)} ${esc(card.versao)}. ${lead}</p>
        </div>
        ${ours ? '<button class="btn-ghost" data-action="reset">↺ Voltar ao nosso melhor</button>' : ''}
      </header>
      ${rows.map(row).join('')}
      <p class="set-note">No jogo: F9 mostra o FPS.</p>
    </section>`;

  const place = (seg, animate) => {
    const on = seg.querySelector('[aria-checked="true"]');
    slideIndicator(seg.querySelector('.seg-indicator'), on, animate);
  };
  const segs = [...el.querySelectorAll('.seg')];
  // A posição só existe depois do layout (e depois do cross-fade começar).
  requestAnimationFrame(() => segs.forEach((s) => place(s, false)));

  const sync = () =>
    segs.forEach((seg) => {
      const v = String(settings[seg.dataset.key]);
      seg.querySelectorAll('.seg-opt').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.value === v)));
      place(seg, true);
    });

  segs.forEach((seg) =>
    seg.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-opt');
      if (!btn || btn.getAttribute('aria-checked') === 'true') return;
      const key = seg.dataset.key;
      const raw = btn.dataset.value;
      settings = { ...settings, [key]: raw === 'true' ? true : raw === 'false' ? false : raw };
      sync();
      onChange(settings);
    }),
  );

  el.querySelector('[data-action="reset"]')?.addEventListener('click', async () => {
    const best = await onReset();
    if (best) {
      settings = { ...best };
      sync();
    }
  });
}
