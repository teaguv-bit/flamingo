// Arte original do Flamingo: o pássaro (logo) e o cenário do pôr do sol (prédios, palmeiras, mar).

export const flamingoSvg = (cls = 'flamingo') => `
<svg class="${cls}" viewBox="0 0 64 64" aria-hidden="true">
  <defs>
    <linearGradient id="fl-g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#ff7aa8"/><stop offset=".55" stop-color="#ff4f8b"/><stop offset="1" stop-color="#ff9a3c"/>
    </linearGradient>
  </defs>
  <path d="M27 30c-9-4-10-10-5-14 4-3 3-8-2-8" fill="none" stroke="url(#fl-g)" stroke-width="3.6" stroke-linecap="round"/>
  <circle cx="20.5" cy="8" r="3.6" fill="url(#fl-g)"/>
  <path d="M17.4 7.6c-3.4.8-4.6 3.6-3.6 6.4l1.9-.8c-.3-1.8.3-3 2.4-3.4z" fill="#2a1830"/>
  <path d="M24 31c1-6 12-9 21-6 7 2.4 10 7 5 10.6-5 3.4-15 4.4-21 2.2C25.6 36.6 23.6 34 24 31z" fill="url(#fl-g)"/>
  <path d="M51 30.5c3 .2 5.6 1.8 6.6 3.8-2.6-.6-4.6-.4-6.4.6z" fill="#ff9a3c"/>
  <path d="M38 38.6V60M38.6 38.4l5.6 9.4-6 2" fill="none" stroke="#ff7aa8" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M33.6 60.4h8.6" stroke="#ff7aa8" stroke-width="1.7" stroke-linecap="round"/>
</svg>`;

// Gerador determinístico (a mesma cena toda vez que a tela abre).
function rng(seed) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
}

function skyline(seed, x0, x1, base, minH, maxH, fill, windows) {
  const r = rng(seed);
  let x = x0;
  let out = '';
  while (x < x1) {
    const w = 18 + r() * 46;
    const h = minH + r() * (maxH - minH);
    out += `<rect x="${x.toFixed(1)}" y="${(base - h).toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" fill="${fill}"/>`;
    if (r() > 0.72) {
      const sw = w * 0.35;
      out += `<rect x="${(x + w / 2 - sw / 2).toFixed(1)}" y="${(base - h - 14).toFixed(1)}" width="${sw.toFixed(1)}" height="14" fill="${fill}"/>`;
    }
    if (windows) {
      for (let wy = base - h + 8; wy < base - 6; wy += 9) {
        for (let wx = x + 4; wx < x + w - 5; wx += 7) {
          if (r() > 0.9) {
            const c = r() > 0.5 ? '#ffb46b' : '#5fd6e6';
            out += `<rect x="${wx.toFixed(1)}" y="${wy.toFixed(1)}" width="2.4" height="3" fill="${c}" opacity=".75"/>`;
          }
        }
      }
    }
    x += w + 2 + r() * 6;
  }
  return out;
}

// Uma palmeira: tronco curvo e folhas penduradas, em coordenadas locais (base em 0,0).
function palm(seed, height, lean) {
  const r = rng(seed);
  const cx = lean;
  const cy = -height;
  let fronds = '';
  const n = 9;
  for (let i = 0; i < n; i++) {
    const a = (-170 + (i * 160) / (n - 1) + (r() - 0.5) * 14) * (Math.PI / 180);
    const len = height * (0.34 + r() * 0.12);
    const tx = cx + Math.cos(a) * len;
    const ty = cy + Math.sin(a) * len * 0.55 + len * 0.42;
    const mx = cx + Math.cos(a) * len * 0.55;
    const my = cy + Math.sin(a) * len * 0.62 - 6;
    fronds += `<path d="M${cx},${cy} Q${mx.toFixed(1)},${(my - 7).toFixed(1)} ${tx.toFixed(1)},${ty.toFixed(1)} Q${mx.toFixed(1)},${(my + 5).toFixed(1)} ${cx},${cy + 3}Z"/>`;
  }
  const trunk = `<path d="M-7,0 C-3,${-height * 0.35} ${lean * 0.4 - 2},${-height * 0.7} ${cx - 3},${cy} L${cx + 3},${cy + 1} C${lean * 0.4 + 5},${-height * 0.7} 4,${-height * 0.35} 7,0Z"/>`;
  return trunk + fronds + `<circle cx="${cx}" cy="${cy + 2}" r="4.5"/>`;
}

export function sceneSvg() {
  return `
<svg class="scene" viewBox="0 0 1200 360" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#1b1036"/><stop offset=".38" stop-color="#4a2490"/>
      <stop offset=".66" stop-color="#c23f8f"/><stop offset=".84" stop-color="#ff6f6a"/><stop offset="1" stop-color="#ff9a3c"/>
    </linearGradient>
    <linearGradient id="sun" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffe29a"/><stop offset=".5" stop-color="#ff9a3c"/><stop offset="1" stop-color="#ff4f8b"/>
    </linearGradient>
    <linearGradient id="sea" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#2b1a4d"/><stop offset="1" stop-color="#0f1016"/>
    </linearGradient>
    <radialGradient id="glow" cx=".5" cy=".5" r=".5">
      <stop offset="0" stop-color="#ff9a3c" stop-opacity=".55"/><stop offset="1" stop-color="#ff4f8b" stop-opacity="0"/>
    </radialGradient>
    <mask id="sun-cut"><rect width="1200" height="360" fill="#fff"/>
      ${[0, 1, 2, 3, 4].map((i) => `<rect x="0" y="${232 + i * 11}" width="1200" height="${2 + i * 1.3}" fill="#000"/>`).join('')}
    </mask>
  </defs>
  <rect class="layer" width="1200" height="360" fill="url(#sky)"/>
  <g class="layer sun-layer">
    <circle cx="800" cy="250" r="190" fill="url(#glow)"/>
    <circle cx="800" cy="262" r="96" fill="url(#sun)" mask="url(#sun-cut)"/>
  </g>
  <g class="layer city-far" opacity=".85">${skyline(7, -40, 1240, 296, 30, 120, '#3b1d66', false)}</g>
  <g class="layer city-near">${skyline(42, -20, 1240, 300, 20, 88, '#1e1238', true)}</g>
  <g class="layer">
    <rect y="298" width="1200" height="62" fill="url(#sea)"/>
    ${[0, 1, 2, 3, 4, 5].map((i) => `<rect x="${800 - (70 - i * 10)}" y="${304 + i * 8}" width="${(70 - i * 10) * 2}" height="2" rx="1" fill="#ff9a3c" opacity="${(0.55 - i * 0.08).toFixed(2)}"/>`).join('')}
  </g>
  <g class="layer palms-far" fill="#1a0f2c">
    <g transform="translate(150 304) scale(.62)">${palm(3, 260, 30)}</g>
    <g transform="translate(1035 304) scale(.55)">${palm(9, 250, -26)}</g>
  </g>
  <g class="layer palms-near" fill="#0f1016">
    <g transform="translate(46 372)">${palm(5, 330, 46)}</g>
    <g transform="translate(118 380) scale(.78)">${palm(11, 300, 18)}</g>
    <g transform="translate(1160 376) scale(.9)">${palm(17, 320, -52)}</g>
  </g>
</svg>`;
}

const ICONS = {
  config: '<path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Zm8 3.5-.1-1.2 2-1.6-2-3.4-2.4 1a8 8 0 0 0-2-1.2L15 3h-4l-.5 2.6a8 8 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6a8 8 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-1a8 8 0 0 0 2 1.2L11 21h4l.5-2.6a8 8 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2Z"/>',
  controle: '<path d="M7 9v4M5 11h4M15.5 10.5h.01M18 12.5h.01M6.5 6h11A4.5 4.5 0 0 1 22 10.5l.6 5.3a2.6 2.6 0 0 1-4.6 2L15.6 15H8.4L6 17.8a2.6 2.6 0 0 1-4.6-2L2 10.5A4.5 4.5 0 0 1 6.5 6Z"/>',
  saves: '<path d="M5 3h11l3 3v15H5zM8 3v5h7V3M8 21v-7h8v7"/>',
  atualizacoes: '<path d="M12 3v12m0 0-4.5-4.5M12 15l4.5-4.5M4 19h16"/>',
  pasta: '<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v9.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z"/>',
  logs: '<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h6"/>',
  play: '<path d="M8 5.5v13l10.5-6.5z" fill="currentColor" stroke="none"/>',
  min: '<path d="M6 12h12"/>',
  close: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
};

export const icon = (name) =>
  `<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
