// Nomes que o usuário vê para cada valor das configurações (compartilhado com a tela de Configurações).
export const LEVEL5 = { muito_baixo: 'Muito baixo', baixo: 'Baixo', medio: 'Médio', alto: 'Alto', muito_alto: 'Muito alto' };
export const TEXTURES = { baixo: 'Baixo', medio: 'Médio', alto: 'Alto' };
export const RESOLUTION = { p720: '720p', p936: '936p', p1080: '1080p', p1440: '1440p' };
export const FSR = { automatico: 'Automático', desempenho_maximo: 'Desempenho máximo', desempenho: 'Desempenho', equilibrado: 'Equilibrado', qualidade: 'Qualidade' };
export const FPS = { f30: '30', f40: '40', f60: '60' };
export const MODE = { janela: 'Janela', tela_cheia: 'Tela cheia' };

/** "AMD Radeon RX 6600" -> "RX 6600"; "AMD Ryzen 5 5500" -> "Ryzen 5 5500". */
export function shortHardware(name) {
  return (name || '')
    .replace(/^(AMD Radeon|NVIDIA GeForce|Intel\(R\) (Arc|Core\(TM\))|AMD|Intel\(R\))\s+/i, '')
    .replace(/\s+(\d+-Core Processor|with Radeon Graphics)$/i, '')
    .trim();
}

export function minutesLabel(m) {
  if (m == null) return '—';
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

export const esc = (s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

/** Uma dica curta embaixo do nome da build, na lateral. */
export const BUILD_HINT = { cnf: 'experimental' };

/** Predefinições do Darner (o que cada uma faz vai na dica). */
export const DARNER_PRESET = { ultra: 'Ultra desempenho', low: 'Baixo', medium: 'Médio', high: 'Alto', veryhigh: 'Muito alto', max: 'Máximo' };
export const DARNER_PRESET_HINT = {
  ultra: 'Series S, 540p: o mais leve',
  low: 'Series S, 540p',
  medium: 'Series S, 720p',
  high: 'Series X, 1080p a 1440p',
  veryhigh: 'Series X, 1440p',
  max: 'Series X, 4K com ray tracing: o mais pesado',
};
/** Builds que usam o nosso Padrão testado (as outras têm regras próprias). */
export const usesOurPadrao = (id) => id === 'larp-amd' || id === 'revictory' || id === 'bogdy';
