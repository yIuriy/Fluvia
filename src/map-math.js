// Contas dos mapas, sem DOM nem CSS (testadas em map-math.test.js).

/** O tamanho de todo mapa é medido em tiles deste zoom (1 tile ≈ 270 km no RS). */
export const MAP_ZOOM = 7;

const WORLD = 2 ** MAP_ZOOM;

/** Latitude e longitude → posição no mapa, em tiles do MAP_ZOOM. */
export function project(lat, lon) {
  const r = (lat * Math.PI) / 180;
  return [((lon + 180) / 360) * WORLD, ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * WORLD];
}

/** O inverso de project; dá a volta no mundo e para nos polos. */
export function unproject(x, y) {
  const ty = Math.max(0, Math.min(WORLD, y));
  return {
    lat: (Math.atan(Math.sinh(Math.PI * (1 - (2 * ty) / WORLD))) * 180) / Math.PI,
    lon: ((((x / WORLD) * 360) % 360) + 360) % 360 - 180,
  };
}

/** Tiles do zoom `z` que cobrem a janela `view` (em tiles do MAP_ZOOM) em volta de lat/lon. */
export function tileList(lat, lon, z, view) {
  const n = 2 ** z;
  const scale = 2 ** (z - MAP_ZOOM);
  const [vw, vh] = [view[0] * scale, view[1] * scale];
  const [xf, yf] = project(lat, lon).map((v) => v * scale);
  const [x0, y0] = [xf - vw / 2, yf - vh / 2];
  const list = [];
  for (let ty = Math.max(0, Math.floor(y0)); ty <= Math.min(n - 1, Math.floor(y0 + vh)); ty++) {
    for (let tx = Math.floor(x0); tx <= Math.floor(x0 + vw); tx++) {
      // +1px evita frestas entre tiles por arredondamento.
      const style = `left:${((tx - x0) / vw) * 100}%;top:${((ty - y0) / vh) * 100}%;width:calc(${100 / vw}% + 1px);height:calc(${100 / vh}% + 1px)`;
      list.push({ z, x: ((tx % n) + n) % n, y: ty, style });
    }
  }
  return list;
}

const SIDES = ["ao norte", "a nordeste", "a leste", "a sudeste", "ao sul", "a sudoeste", "a oeste", "a noroeste"];

/** "120 km a nordeste de Pelotas". */
export function whereabouts(from, to) {
  const rad = Math.PI / 180;
  const [a, b, d] = [from.lat * rad, to.lat * rad, (to.lon - from.lon) * rad];
  const hav = Math.sin((b - a) / 2) ** 2 + Math.cos(a) * Math.cos(b) * Math.sin(d / 2) ** 2;
  const km = 2 * 6371 * Math.asin(Math.sqrt(hav));
  if (km < 5) return from.name;
  const angle = Math.atan2(Math.sin(d) * Math.cos(b), Math.cos(a) * Math.sin(b) - Math.sin(a) * Math.cos(b) * Math.cos(d));
  return `${Math.round(km)} km ${SIDES[(Math.round(angle / (Math.PI / 4)) + 8) % 8]} de ${from.name}`;
}

/** Largura do mapa em km e um tamanho redondo para a barra de escala. */
export function mapScale(lat, width) {
  const km = (width * 40075 * Math.cos((lat * Math.PI) / 180)) / 2 ** MAP_ZOOM;
  const bar = km > 700 ? 200 : km > 400 ? 100 : 50;
  return { bar, part: bar / km };
}

// ---------- Cores ----------
// Escalas: lista de [valor, cor], com a cor variando em linha reta entre um ponto e outro.

/** Temperatura do ar e do solo (°C). Fixa, para a mesma cor valer em qualquer hora. */
export const TEMP_COLORS = [
  [-10, "#6a3d9a"], [0, "#3b5bdb"], [10, "#22b8cf"], [18, "#40c057"], [24, "#ffe066"],
  [30, "#ff922b"], [36, "#e03131"], [44, "#7a0c2e"], [55, "#3d0418"],
];
/** Tabelas oficiais da NASA, resumidas aos pontos em que a cor muda de rumo. */
export const IR_COLORS = [
  [-80, "#e6e6e6"], [-70.6, "#050505"], [-69.6, "#1a0000"], [-60.6, "#ff0000"], [-50.6, "#ffff00"],
  [-40.6, "#00ff00"], [-31.6, "#004056"], [-29.85, "#000073"], [-19.35, "#00ffff"], [-18.85, "#c5c5c5"],
  [40, "#2e2e2e"],
];
/** Radar (dBZ), da tabela "Universal Blue" da RainViewer. */
export const RADAR_COLORS = [
  [-10, "#636159"], [5, "#928871"], [10, "#cec087"], [14, "#ded097"], [15, "#88ddee"], [20, "#00a3e0"],
  [29, "#005b8e"], [34, "#004768"], [35, "#ffee00"], [44, "#ff8100"], [45, "#ff4400"], [50, "#c10000"],
  [54, "#5d0000"], [55, "#ffaaff"], [64, "#ff4eff"], [65, "#ffffff"],
];
export const SOIL_COLORS = [
  [0, "#ffa200"], [0.117, "#fffe00"], [0.235, "#008200"], [0.352, "#00fcff"], [0.472, "#0000ff"], [0.6, "#060664"],
];

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** Cor [r, g, b] de um valor na escala. */
export function colorAt(stops, v) {
  let i = 1;
  while (i < stops.length - 1 && v > stops[i][0]) i++;
  const [[a, ca], [b, cb]] = [stops[i - 1], stops[i]];
  const f = Math.max(0, Math.min(1, (v - a) / (b - a)));
  const [from, to] = [rgb(ca), rgb(cb)];
  return from.map((c, k) => Math.round(c + (to[k] - c) * f));
}

/** A escala entre `min` e `max` como gradiente CSS, com as cores na posição do valor. */
export function gradient(stops, min, max) {
  const css = (v) => `rgb(${colorAt(stops, v)}) ${(((v - min) / (max - min)) * 100).toFixed(1)}%`;
  const inside = stops.map(([v]) => v).filter((v) => v > min && v < max);
  return `linear-gradient(90deg, ${[min, ...inside, max].map(css).join(", ")})`;
}

/** O inverso de colorAt: valor cuja cor é a mais próxima de [r, g, b]. */
export function valueAt(stops, color) {
  let best = [Infinity, null];
  for (let i = 1; i < stops.length; i++) {
    const [[a, ca], [b, cb]] = [stops[i - 1], stops[i]];
    const from = rgb(ca);
    const way = rgb(cb).map((c, k) => c - from[k]);
    const len = way.reduce((s, w) => s + w * w, 0) || 1;
    const f = Math.max(0, Math.min(1, way.reduce((s, w, k) => s + w * (color[k] - from[k]), 0) / len));
    const off = way.reduce((s, w, k) => s + (from[k] + w * f - color[k]) ** 2, 0);
    if (off < best[0]) best = [off, a + (b - a) * f];
  }
  return best[1];
}

/**
 * Temperatura no ponto (x, y) de uma imagem infravermelha `{ data, width, height }`; null sem dado.
 * O cinza aparece duas vezes na escala: nuvem abaixo de −70 °C e tudo acima de −19 °C.
 * Quem decide é a primeira cor em volta: o topo muito frio é sempre cercado de vermelho.
 */
export function infraredAt({ data, width, height }, x, y) {
  const at = (px, py) => {
    const i = (py * width + px) * 4;
    return data[i + 3] < 128 ? null : [data[i], data[i + 1], data[i + 2]];
  };
  const gray = (c) => Math.max(...c) - Math.min(...c) < 26;
  const color = at(x, y);
  if (!color) return null;
  if (!gray(color)) return valueAt(IR_COLORS.slice(1, 10), color);
  let cold = 0;
  for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
    for (let [px, py] = [x + dx, y + dy]; px >= 0 && py >= 0 && px < width && py < height; px += dx, py += dy) {
      const c = at(px, py);
      if (!c || gray(c)) continue;
      cold += c[0] > c[1] && c[0] > c[2] ? 1 : -1;
      break;
    }
  }
  return valueAt(cold > 0 ? IR_COLORS.slice(0, 2) : IR_COLORS.slice(-2), color);
}

/** Intensidade da chuva pelo eco do radar. */
export function rainText(dbz) {
  if (dbz == null) return "Sem chuva no radar";
  if (dbz < 15) return "Garoa ou quase nada";
  if (dbz < 30) return "Chuva fraca";
  if (dbz < 40) return "Chuva moderada";
  return dbz < 50 ? "Chuva forte" : "Chuva muito forte, pode ter granizo";
}

// ---------- Malha de temperatura ----------

// Curva suave que passa por b e c (Catmull-Rom).
const curve = (a, b, c, d, t) =>
  b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)));

/** Valor em (x, y) de uma malha nx × ny, em passos a partir do canto. Fora dela ou sem dado: null. */
export function interpolate(values, nx, ny, x, y) {
  if (x < 0 || y < 0 || x > nx - 1 || y > ny - 1) return null;
  const [ix, iy] = [Math.min(nx - 2, Math.floor(x)), Math.min(ny - 2, Math.floor(y))];
  const clamp = (v, n) => Math.max(0, Math.min(n - 1, v));
  const at = (cx, cy) => values[clamp(cy, ny) * nx + clamp(cx, nx)];
  if ([at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1)].some((v) => v == null)) return null;
  const row = (cy) => {
    const near = [at(ix, iy), at(ix + 1, iy)];
    const p = [0, 1, 2, 3].map((k) => at(ix - 1 + k, cy) ?? near[k < 2 ? 0 : 1]);
    return curve(...p, x - ix);
  };
  return curve(row(iy - 1), row(iy), row(iy + 1), row(iy + 2), y - iy);
}

// ---------- Datas ----------

/** "15:30 · há 55 min" para imagens com hora; "23/12 · há 3 dias" para as diárias. */
export function imageAge(time, now = Date.now()) {
  if (!time.includes("T")) {
    const [y, m, d] = time.split("-").map(Number);
    const today = new Date(now);
    const days = Math.round((Date.UTC(today.getFullYear(), today.getMonth(), today.getDate()) - Date.UTC(y, m - 1, d)) / 864e5);
    const ago = days <= 0 ? "hoje" : days === 1 ? "ontem" : `há ${days} dias`;
    return `${String(d).padStart(2, "0")}/${String(m).padStart(2, "0")} · ${ago}`;
  }
  const at = new Date(time);
  const min = Math.max(0, Math.round((now - at) / 6e4));
  const ago = min < 60 ? `${min} min` : `${Math.floor(min / 60)} h${min % 60 ? ` ${min % 60} min` : ""}`;
  return `${at.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })} · há ${ago}`;
}

/** Imagem de satélite 10 min mais velha que `info` ({ time, url }); null nas diárias. */
export function olderImage(info) {
  if (!info.time?.includes("T")) return null;
  const time = new Date(Date.parse(info.time) - 6e5).toISOString().replace(".000Z", "Z");
  return { ...info, time, url: info.url.replace(info.time, time) };
}
