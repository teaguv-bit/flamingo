import { esc } from '../labels.js';

const when = (b) => {
  // Nome em UTC "AAAA-MM-DD_HH-MM-SS[-n]" -> data e hora locais.
  const m = b.nome.match(/^(\d{4})-(\d{2})-(\d{2})_(\d{2})-(\d{2})-(\d{2})/);
  if (!m) return b.nome;
  const d = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]));
  return d.toLocaleString('pt-BR', { dateStyle: 'short', timeStyle: 'short' });
};

/**
 * Tela "Saves": para cada build instalada, abrir a pasta, fazer backup, restaurar um backup
 * e (só no PC do dono) carregar o save de teste do cais. `infos[id]` = saves_info.
 */
export function renderSaves(el, builds, infos, { saveUnico, onSaveUnico, onOpen, onBackup, onRestore, onTestSave }) {
  const section = (b) => {
    const info = infos[b.id];
    if (!info) return '';
    const list = info.backups.length
      ? `<ul class="bk-list">${info.backups
          .slice(0, 8)
          .map(
            (k) => `<li class="bk-item"><span>${esc(when(k))}</span>
              <button class="link" data-restore="${esc(b.id)}" data-nome="${esc(k.nome)}">Restaurar</button></li>`,
          )
          .join('')}</ul>`
      : '<p class="empty">Nenhum backup ainda.</p>';
    return `<div class="panel saves-build">
        <div class="saves-head">
          <h2 class="panel-title">${esc(b.nome)}</h2>
          <span class="set-hint">${info.tem_saves ? 'Com saves' : 'Ainda sem saves (jogue uma vez)'}</span>
        </div>
        <div class="saves-actions">
          <button class="btn-ghost" data-backup="${esc(b.id)}" ${info.tem_saves ? '' : 'disabled'}>Fazer backup agora</button>
          <button class="link" data-open-saves="${esc(b.id)}">Abrir pasta dos saves</button>
          <button class="link" data-open-backups="${esc(b.id)}">Abrir pasta dos backups</button>
          ${info.save_de_teste ? `<button class="link" data-test="${esc(b.id)}">Carregar o save de teste do cais</button>` : ''}
        </div>
        ${list}
      </div>`;
  };

  const installed = builds.filter((b) => b.instalada);
  el.innerHTML = `
    <section class="page settings">
      <header class="settings-head">
        <div>
          <h1 class="page-title">Saves</h1>
          <p class="page-lead">Os backups ficam só neste PC. Antes de restaurar, o Flamingo guarda os saves atuais num backup automático.</p>
        </div>
      </header>
      <div class="set-row">
        <div class="set-label"><span class="set-name">Um save só para todas as builds</span>
          <span class="set-hint">Ao jogar, a build recebe o save da última que você jogou. Os saves que estavam nela vão para um backup antes.</span></div>
        <label class="toggle"><input type="checkbox" data-save-unico ${saveUnico ? 'checked' : ''} /><span>${saveUnico ? 'Ligado' : 'Desligado'}</span></label>
      </div>
      ${installed.length ? installed.map(section).join('') : '<p class="empty">Instale uma build para ver os saves aqui.</p>'}
    </section>`;

  // Uma ação por vez: todos os botões de saves ficam travados enquanto uma roda.
  const all = () => [...el.querySelectorAll('[data-backup], [data-restore], [data-test]')];
  const busy = (_btn, fn) => async () => {
    const was = all().map((b) => [b, b.disabled]);
    all().forEach((b) => (b.disabled = true));
    try {
      await fn();
    } finally {
      was.forEach(([b, d]) => (b.disabled = d));
    }
  };
  el.querySelectorAll('[data-backup]').forEach((b) => b.addEventListener('click', busy(b, () => onBackup(b.dataset.backup))));
  el.querySelectorAll('[data-restore]').forEach((b) =>
    b.addEventListener('click', busy(b, () => onRestore(b.dataset.restore, b.dataset.nome))),
  );
  el.querySelectorAll('[data-test]').forEach((b) => b.addEventListener('click', busy(b, () => onTestSave(b.dataset.test))));
  const unico = el.querySelector('[data-save-unico]');
  unico.addEventListener('change', () => {
    unico.nextElementSibling.textContent = unico.checked ? 'Ligado' : 'Desligado';
    onSaveUnico(unico.checked);
  });
  el.querySelectorAll('[data-open-saves]').forEach((b) => b.addEventListener('click', () => onOpen('saves', b.dataset.openSaves)));
  el.querySelectorAll('[data-open-backups]').forEach((b) => b.addEventListener('click', () => onOpen('backups', b.dataset.openBackups)));
}
