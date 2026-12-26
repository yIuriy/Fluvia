// Gráficos SVG simples com eixos, sem biblioteca. Usados no painel e na aba Estação.

// Largura do desenho quando o gráfico não diz outra. Perto da largura real na tela, o texto
// dos eixos fica no tamanho certo (no celular, 640 deixaria tudo minúsculo).
let defaultWidth = 640;
export function setDefaultChartWidth(px) {
  defaultWidth = Math.round(Math.min(640, Math.max(300, px)));
}

const FULL_PAD ={ left: 46, right: 10, top: 10, bottom: 22 };
const COMPACT_PAD = { left: 4, right: 4, top: 5, bottom: 5 };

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
 * marks: [{ value, cls }] linhas tracejadas (ex.: cotas de alerta),
 * tipUnit (sufixo no tooltip; padrão = unit), tipDecimals (casas no tooltip; padrão = decimals),
 * area (preenche abaixo da linha), compact (sem eixos nem grade: para os widgets pequenos; o tooltip continua funcionando).
 */
export function lineChart(
  series,
  {
    height = 170,
    width = defaultWidth,
    unit = "",
    decimals = 0,
    bars = false,
    marks = [],
    max = Infinity,
    tipUnit = unit,
    tipDecimals = decimals,
    compact = false,
    area = false,
  } = {},
) {
  const W = width;
  const PAD = compact ? COMPACT_PAD : FULL_PAD;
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
  if (!compact) {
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
        svg += `<rect class="bar ${s.cls}" x="${(x(t) - bw / 2).toFixed(1)}" y="${y(v).toFixed(1)}" width="${bw.toFixed(1)}" height="${(y(0) - y(v)).toFixed(1)}"/>`;
      }
    } else {
      for (const seg of segments(pts)) {
        const d = seg.map(([t, v]) => `${x(t).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
        if (area && seg.length > 1) {
          const base = H - PAD.bottom;
          svg += `<polygon class="area ${s.cls}" points="${x(seg[0][0]).toFixed(1)},${base} ${d} ${x(seg.at(-1)[0]).toFixed(1)},${base}"/>`;
        }
        svg += seg.length === 1
          ? `<circle class="dot ${s.cls}" cx="${x(seg[0][0]).toFixed(1)}" cy="${y(seg[0][1]).toFixed(1)}" r="2"/>`
          : `<polyline class="line ${s.cls}" points="${d}"/>`;
      }
    }
  }
  // Dados para o tooltip: pontos já em coordenadas do desenho.
  const id = registerChart({
    W,
    top: PAD.top,
    bottom: H - PAD.bottom,
    left: PAD.left,
    right: W - PAD.right,
    unit: tipUnit,
    decimals: tipDecimals,
    bars,
    series: series.map((s) => ({
      label: s.label ?? "",
      cls: s.cls,
      pts: s.points
        .filter(([, v]) => v != null && Number.isFinite(v))
        .map(([t, v]) => [x(t), bars ? y(Math.max(v, 0)) : y(v), t, v]),
    })),
  });
  return `<svg class="chart${compact ? " compact" : ""}" viewBox="0 0 ${W} ${H}" role="img" data-chart="${id}">${svg}</svg>`;
}

// ---------- Tooltip ----------
// Cada gráfico renderizado guarda seus pontos aqui; o listener único em enableChartHover
// acha o ponto mais próximo do mouse. Só os últimos gráficos ficam guardados.

const REGISTRY = new Map();
let nextId = 0;

function registerChart(data) {
  const id = `c${++nextId}`;
  REGISTRY.set(id, data);
  while (REGISTRY.size > 80) REGISTRY.delete(REGISTRY.keys().next().value);
  return id;
}

/** Índice do ponto com x mais próximo (pts ordenados por x). */
function nearest(pts, x) {
  let lo = 0;
  let hi = pts.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (pts[mid][0] < x) lo = mid;
    else hi = mid;
  }
  return Math.abs(pts[lo][0] - x) <= Math.abs(pts[hi][0] - x) ? lo : hi;
}

const SVG_NS = "http://www.w3.org/2000/svg";
const fmtWhen = (ms) =>
  new Date(ms).toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });

/** Liga o tooltip para todos os gráficos dentro de `root` (chamar uma vez por janela). */
export function enableChartHover(root = document) {
  const tip = document.createElement("div");
  tip.className = "chart-tip";
  tip.hidden = true;
  document.body.append(tip);
  let active = null; // { svg, line, dots }

  function hide() {
    tip.hidden = true;
    if (active) {
      active.line.remove();
      active.dots.forEach((d) => d.remove());
      active = null;
    }
  }

  function overlayFor(svg, data) {
    if (active?.svg === svg) return active;
    hide();
    const line = document.createElementNS(SVG_NS, "line");
    line.setAttribute("class", "hover-line");
    line.setAttribute("y1", data.top);
    line.setAttribute("y2", data.bottom);
    const dots = data.series.map((s) => {
      const c = document.createElementNS(SVG_NS, "circle");
      c.setAttribute("class", `hover-dot ${s.cls}`);
      c.setAttribute("r", data.bars ? 0 : 4);
      return c;
    });
    svg.append(line, ...dots);
    active = { svg, line, dots };
    return active;
  }

  // Mouse (PC) e dedo (celular): pointer events cobrem os dois.
  function show(e) {
    const svg = e.target.closest?.("svg.chart");
    const data = svg && REGISTRY.get(svg.dataset.chart);
    if (!data) return hide();
    const rect = svg.getBoundingClientRect();
    const mx = ((e.clientX - rect.left) / rect.width) * data.W;
    if (mx < data.left - 6 || mx > data.right + 6) return hide();

    // Ponto mais próximo entre todas as séries define o instante; as outras mostram o valor nele.
    let best = null;
    for (const s of data.series) {
      if (!s.pts.length) continue;
      const p = s.pts[nearest(s.pts, mx)];
      if (!best || Math.abs(p[0] - mx) < Math.abs(best[0] - mx)) best = p;
    }
    if (!best) return hide();
    const { line, dots } = overlayFor(svg, data);
    line.setAttribute("x1", best[0]);
    line.setAttribute("x2", best[0]);

    const rows = [];
    data.series.forEach((s, i) => {
      if (!s.pts.length) return dots[i].setAttribute("visibility", "hidden");
      const p = s.pts[nearest(s.pts, best[0])];
      // Séries com buraco no instante (ex.: rajada não informada) ficam de fora.
      if (Math.abs(p[0] - best[0]) > (data.right - data.left) / 40) {
        dots[i].setAttribute("visibility", "hidden");
        return;
      }
      dots[i].setAttribute("visibility", "visible");
      dots[i].setAttribute("cx", p[0]);
      dots[i].setAttribute("cy", p[1]);
      const value = `${fmtNum(p[3], data.decimals)}${data.unit}`;
      rows.push(
        s.label
          ? `<div><i class="sw ${s.cls}"></i>${s.label}: <b>${value}</b></div>`
          : `<div><b>${value}</b></div>`,
      );
    });
    tip.innerHTML = `<div class="when">${fmtWhen(best[2])}</div>${rows.join("")}`;
    tip.hidden = false;
    // Perto da borda direita, o tooltip vai para a esquerda do cursor.
    // No toque, fica bem acima do dedo para não ser coberto por ele.
    const { width, height } = tip.getBoundingClientRect();
    const gap = e.pointerType === "touch" ? 28 : 10;
    const left = e.clientX + 14 + width > innerWidth ? e.clientX - 14 - width : e.clientX + 14;
    tip.style.left = `${Math.max(4, Math.min(left, innerWidth - width - 4))}px`;
    tip.style.top = `${Math.max(4, e.clientY - height - gap)}px`;
  }

  root.addEventListener("pointermove", show);
  // Toque: tocar no gráfico mostra; tocar fora esconde.
  root.addEventListener("pointerdown", (e) => (e.target.closest?.("svg.chart") ? show(e) : hide()));
  root.addEventListener("pointerleave", (e) => e.pointerType === "mouse" && hide());
  addEventListener("scroll", hide, { passive: true });
}

/** Legenda com a cor de cada série. */
export function legend(series) {
  return `<div class="legend">${series
    .map((s) => `<span><i class="sw ${s.cls}"></i>${s.label}</span>`)
    .join("")}</div>`;
}
