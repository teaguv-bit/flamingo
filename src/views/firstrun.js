import { esc } from '../labels.js';
import { flamingoSvg, sceneSvg } from './art.js';

/**
 * Boas-vindas (primeira vez). `state` já passou por adopt_existing.
 * `onPick()` abre o seletor de pasta e devolve o caminho (ou null);
 * `onConfirm(path)` valida e prepara a pasta (Promise<string resultado>, rejeita com a mensagem).
 * `onDone()` vai para a tela da build.
 */
export function renderFirstRun(el, state, { onPick, onConfirm, onDone }) {
  const larp = state.builds.find((b) => b.instalada);
  let folder = state.game_dir;

  el.innerHTML = `
    <section class="welcome">
      ${sceneSvg()}
      <div class="welcome-shade"></div>
      <div class="welcome-card">
        ${flamingoSvg('welcome-bird')}
        <h1 class="welcome-title">Bem-vindo ao Flamingo</h1>
        ${
          larp
            ? `<p class="welcome-found">Encontramos o ${esc(larp.nome)} ${esc(larp.versao)} já instalado.</p>`
            : '<p class="welcome-found">Escolha a pasta do jogo. Depois é só clicar em Instalar: o Flamingo baixa a build recomendada e deixa tudo pronto.</p>'
        }
        <div class="welcome-step">
          <span class="welcome-label">Pasta do jogo</span>
          <span class="welcome-path" data-path>${folder ? esc(folder) : 'Escolha a pasta onde está o gta6.exe'}</span>
          <button class="btn-ghost" data-action="pick">${folder ? 'Escolher outra pasta' : 'Escolher pasta do jogo'}</button>
        </div>
        <p class="welcome-msg" data-msg role="status"></p>
        <button class="play-main welcome-go" data-action="go" ${folder ? '' : 'disabled'}>
          <span class="play-label"><span class="play-text">Começar</span></span>
        </button>
      </div>
    </section>`;

  const pathEl = el.querySelector('[data-path]');
  const msg = el.querySelector('[data-msg]');
  const go = el.querySelector('[data-action="go"]');
  const pick = el.querySelector('[data-action="pick"]');

  const say = (text, kind) => {
    msg.textContent = text;
    msg.className = `welcome-msg ${kind ? `is-${kind}` : ''}`;
  };

  pick.addEventListener('click', async () => {
    const chosen = await onPick();
    if (!chosen) return;
    folder = chosen;
    pathEl.textContent = folder;
    pick.textContent = 'Escolher outra pasta';
    go.disabled = false;
    say('');
  });

  go.addEventListener('click', async () => {
    if (!folder) return;
    go.disabled = true;
    try {
      await onConfirm(folder);
      say('Preparamos a pasta do jogo.', 'ok');
      setTimeout(onDone, 900);
    } catch (e) {
      say(String(e), 'warn');
      go.disabled = false;
    }
  });
}
