// Textos que o usuário vê, compartilhados entre as telas.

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
export const BUILD_HINT = {};

