// Todas as animações (GSAP). Com "reduzir movimento" ligado no Windows, nada se mexe sozinho.
import { gsap } from 'gsap';

export const reducedMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/** A entrada da janela: a única animação que acontece sem o usuário fazer nada (além das palmeiras). */
export function intro() {
  if (reducedMotion()) return;
  const tl = gsap.timeline({ defaults: { ease: 'power3.out' } });
  tl.from('#sidebar > *', { x: -18, autoAlpha: 0, duration: 0.6, stagger: 0.07 })
    .from('.scene .layer', { y: 26, autoAlpha: 0, duration: 1.1, stagger: 0.09 }, 0.05)
    .from('.hero-title > *', { y: 18, autoAlpha: 0, duration: 0.7, stagger: 0.08 }, 0.45)
    .from('.content > * > *', { y: 14, autoAlpha: 0, duration: 0.5, stagger: 0.05 }, 0.6);
}

/** Palmeiras balançando devagar, em direções opostas (dá profundidade). */
export function drift() {
  gsap.killTweensOf('.palms-near, .palms-far');
  if (reducedMotion()) return;
  gsap.to('.palms-near', { x: 14, rotation: 0.6, transformOrigin: '50% 100%', duration: 9, ease: 'sine.inOut', yoyo: true, repeat: -1 });
  gsap.to('.palms-far', { x: -7, duration: 13, ease: 'sine.inOut', yoyo: true, repeat: -1 });
}

/** Troca de tela com cross-fade. */
export function crossFade(el, render) {
  if (reducedMotion()) {
    render();
    return;
  }
  gsap.to(el, {
    autoAlpha: 0,
    duration: 0.16,
    ease: 'power1.in',
    onComplete() {
      render();
      gsap.fromTo(el, { autoAlpha: 0, y: 8 }, { autoAlpha: 1, y: 0, duration: 0.32, ease: 'power2.out', clearProps: 'transform' });
    },
  });
}

/**
 * Botão de jogar: brilho ao passar o mouse; ao apertar, encolhe, uma faixa de luz atravessa e o
 * texto vira "Iniciando…" até `action()` terminar.
 */
export function wirePlayButton(btn, action) {
  const text = btn.querySelector('.play-text');
  const sweep = btn.querySelector('.play-sweep');
  const original = text.textContent;
  const calm = reducedMotion();

  if (!calm) {
    btn.addEventListener('mouseenter', () => !btn.disabled && gsap.to(btn, { '--glow': 1, duration: 0.35, ease: 'power2.out' }));
    btn.addEventListener('mouseleave', () => gsap.to(btn, { '--glow': 0, duration: 0.5, ease: 'power2.out' }));
  }

  btn.addEventListener('click', async () => {
    if (btn.disabled) return;
    text.textContent = 'Iniciando…';
    btn.classList.add('is-starting');
    if (!calm) {
      gsap.timeline()
        .to(btn, { scale: 0.96, duration: 0.1, ease: 'power2.out' })
        .to(btn, { scale: 1, duration: 0.5, ease: 'elastic.out(1, 0.5)' });
      if (sweep) gsap.fromTo(sweep, { xPercent: -120 }, { xPercent: 120, duration: 0.9, ease: 'power2.inOut' });
    }
    try {
      await action();
    } finally {
      text.textContent = original;
      btn.classList.remove('is-starting');
    }
  });
}

export function toastIn(el) {
  if (reducedMotion()) return;
  gsap.fromTo(el, { y: 24, autoAlpha: 0 }, { y: 0, autoAlpha: 1, duration: 0.45, ease: 'back.out(1.6)' });
}

/** Indicador do seletor deslizando até a opção escolhida. */
export function slideIndicator(indicator, target, animate) {
  if (!indicator || !target) return;
  const props = { x: target.offsetLeft, width: target.offsetWidth };
  if (!animate || reducedMotion()) gsap.set(indicator, props);
  else gsap.to(indicator, { ...props, duration: 0.35, ease: 'power3.out' });
}
