// Gráficos SVG simples com eixos, sem biblioteca. Usados no painel e na aba Estação.

const PAD = { left: 46, right: 10, top: 10, bottom: 22 };

const fmtNum = (v, decimals) =>
  v.toLocaleString("pt-BR", { minimumFractionDigits: decimals, maximumFractionDigits: decimals });

function fmtTick(ms, spanH) {
  const d = new Date(ms);
  if (spanH <= 36) return d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
  if (spanH <= 96) return `${d.toLocaleDateString("pt-BR", { day: "2-digit" })} ${d.getHours()}h`;
  return d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" });
}

/** Divide a série onde há buracos maiores que 3× o intervalo típico (estação sem transmitir). */
function segments(points) {
  if (points.length < 3) return [points];
  const gaps = points.slice(1).map((p, i) => p[0] - points[i][0]).sort((a, b) => a - b);
  const typical = gaps[Math.floor(gaps.length / 2)] || 1;
  const out = [[points[0]]];
  for (let i = 1; i < points.length; i++) {
    if (points[i][0] - points[i - 1][0] > typical * 3) out.push([]);
    out.at(-1).push(points[i]);
  }
  return out;
}

/**
 * series: [{ points: [[ms, valor], ...], cls: "s1" | "s2" | ..., label }]
 * opções: max (teto do eixo), height, width (largura do desenho; use perto da largura real para o texto não encolher),
 * unit (sufixo dos rótulos), decimals, bars (colunas a partir de zero),
 * marks: [{ value, cls }] linhas tracejadas (ex.: cotas de alerta).
 */
export function lineChart(
  series,
  { height = 170, width = 640, unit = "", decimals = 0, bars = false, marks = [], max = Infinity } = {},
) {
  const W = width;
  const points = series.flatMap((s) => s.points).filter(([, v]) => v != null && Number.isFinite(v));
  if (!points.length) return `<p class="muted small">Sem dados no período.</p>`;

  const ts = points.map(([t]) => t);
  const vs = points.map(([, v]) => v);
  const t0 = Math.min(...ts);
  const t1 = Math.max(Math.max(...ts), t0 + 1);
  let lo = bars ? 0 : Math.min(...vs);
  let hi = Math.max(...vs);
  const span0 = Math.max(hi - lo, 1e-9);
  // Cotas só entram na escala se estiverem perto dos dados; senão achatariam a linha.
  const shownMarks = marks.filter((m) => m.value != null && m.value > lo - span0 && m.value < hi + span0);
  for (const m of shownMarks) {
    lo = Math.min(lo, m.value);
    hi = Math.max(hi, m.value);
  }
  if (hi - lo < 10 ** -decimals) hi = lo + 10 ** -decimals * 4;
  const margin = (hi - lo) * 0.08;
  // Margem abaixo só se não cruzar o zero em grandezas que nunca são negativas (vento, chuva, umidade).
  if (!bars) lo = lo >= 0 ? Math.max(0, lo - margin) : lo - margin;
  // `max`: teto físico da grandeza (ex.: umidade 100%).
  hi = Math.min(hi + margin, Math.max(max, Math.max(...vs)));

  const H = height;
  const iw = W - PAD.left - PAD.right;
  const ih = H - PAD.top - PAD.bottom;
  const x = (t) => PAD.left + ((t - t0) / (t1 - t0)) * iw;
  const y = (v) => PAD.top + ((hi - v) / (hi - lo)) * ih;

  let svg = "";
  // Grade e rótulos do eixo Y (3 linhas).
  for (let i = 0; i <= 2; i++) {
    const v = lo + ((hi - lo) * i) / 2;
    const yy = y(v).toFixed(1);
    svg += `<line class="grid" x1="${PAD.left}" x2="${W - PAD.right}" y1="${yy}" y2="${yy}"/>`;
    svg += `<text x="${PAD.left - 6}" y="${yy}" text-anchor="end" dominant-baseline="middle">${fmtNum(v, decimals)}${unit}</text>`;
  }
  // Rótulos do eixo X (5 marcas).
  const spanH = (t1 - t0) / 3.6e6;
  for (let i = 0; i <= 4; i++) {
    const t = t0 + ((t1 - t0) * i) / 4;
    const anchor = i === 0 ? "start" : i === 4 ? "end" : "middle";
    svg += `<text x="${x(t).toFixed(1)}" y="${H - 6}" text-anchor="${anchor}">${fmtTick(t, spanH)}</text>`;
  }
  for (const m of shownMarks) {
    const yy = y(m.value).toFixed(1);
    svg += `<line class="mark ${m.cls ?? ""}" x1="${PAD.left}" x2="${W - PAD.right}" y1="${yy}" y2="${yy}"/>`;
  }
  for (const s of series) {
    const pts = s.points.filter(([, v]) => v != null && Number.isFinite(v));
    if (bars) {
      const bw = Math.max(1.5, (iw / Math.max(pts.length, 1)) * 0.75);
      for (const [t, v] of pts) {
        if (v <= 0) continue;
        svg += `<rect class="bar ${s.cls}" x="${(x(t) - bw / 2).toFixed(1)}" y="${y(v).toFixed(1)}" width="${bw.toFixed(1)}" height="${(y(0) - y(v)).toFixed(1)}"><title>${fmtNum(v, decimals)}${unit}</title></rect>`;
      }
    } else {
      for (const seg of segments(pts)) {
        const d = seg.map(([t, v]) => `${x(t).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
        svg += seg.length === 1
          ? `<circle class="dot ${s.cls}" cx="${x(seg[0][0]).toFixed(1)}" cy="${y(seg[0][1]).toFixed(1)}" r="2"/>`
          : `<polyline class="line ${s.cls}" points="${d}"/>`;
      }
    }
  }
  return `<svg class="chart" viewBox="0 0 ${W} ${H}" role="img">${svg}</svg>`;
}

/** Legenda com a cor de cada série. */
export function legend(series) {
  return `<div class="legend">${series
    .map((s) => `<span><i class="sw ${s.cls}"></i>${s.label}</span>`)
    .join("")}</div>`;
}
