import "./radar.css";
import { lineChart } from "./chart.js";

// Renderizadores dos widgets. Cada um recebe { weather, config, widget } e devolve HTML.
// Para criar um widget novo: adicione uma função aqui e um item em "widgets" no config.json
// com "kind" igual à chave.

// Códigos WMO usados pela Open-Meteo.
const WMO = {
  0: ["☀️", "Céu limpo"],
  1: ["🌤️", "Poucas nuvens"],
  2: ["⛅", "Parcialmente nublado"],
  3: ["☁️", "Nublado"],
  45: ["🌫️", "Neblina"],
  48: ["🌫️", "Neblina com geada"],
  51: ["🌦️", "Garoa fraca"],
  53: ["🌦️", "Garoa"],
  55: ["🌦️", "Garoa forte"],
  56: ["🌧️", "Garoa congelante"],
  57: ["🌧️", "Garoa congelante forte"],
  61: ["🌧️", "Chuva fraca"],
  63: ["🌧️", "Chuva"],
  65: ["🌧️", "Chuva forte"],
  66: ["🌧️", "Chuva congelante"],
  67: ["🌧️", "Chuva congelante forte"],
  71: ["🌨️", "Neve fraca"],
  73: ["🌨️", "Neve"],
  75: ["🌨️", "Neve forte"],
  77: ["🌨️", "Grãos de neve"],
  80: ["🌦️", "Pancadas fracas"],
  81: ["🌧️", "Pancadas de chuva"],
  82: ["⛈️", "Pancadas fortes"],
  85: ["🌨️", "Pancadas de neve"],
  86: ["🌨️", "Pancadas de neve fortes"],
  95: ["⛈️", "Trovoada"],
  96: ["⛈️", "Trovoada com granizo"],
  99: ["⛈️", "Trovoada com granizo forte"],
};

const wmo = (code) => WMO[code] ?? ["❔", "Sem dados"];
const round = (n) => (n == null ? "–" : Math.round(n));
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const loading = `<p class="muted">Carregando…</p>`;

export const renderers = {
  temperature({ weather, config }) {
    const c = weather?.current;
    if (!c) return loading;
    const [icon, label] = wmo(c.weather_code);
    const hora = c.time ? c.time.slice(11, 16) : "";
    return `
      <header class="row">
        <span class="place">${esc(config.location.name)}</span>
        <span class="muted small">${hora}</span>
      </header>
      <div class="row big">
        <span class="icon">${icon}</span>
        <span class="temp">${round(c.temperature_2m)}°</span>
      </div>
      <p class="label">${label}</p>
      <footer class="row small muted">
        <span>Sensação ${round(c.apparent_temperature)}°</span>
        <span>💧 ${round(c.relative_humidity_2m)}%</span>
        <span>💨 ${round(c.wind_speed_10m)} km/h</span>
      </footer>`;
  },

  forecast({ weather, widget }) {
    const d = weather?.daily;
    if (!d) return loading;
    const days = Math.min(widget.days ?? 5, d.time.length);
    const rows = d.time.slice(0, days).map((t, i) => {
      const [icon] = wmo(d.weather_code[i]);
      const nome =
        i === 0 ? "Hoje" : new Date(`${t}T12:00`).toLocaleDateString("pt-BR", { weekday: "short" }).replace(".", "");
      return `
        <li class="row">
          <span class="day">${nome}</span>
          <span class="icon">${icon}</span>
          <span class="muted small">${round(d.precipitation_probability_max[i])}%</span>
          <span class="minmax"><b>${round(d.temperature_2m_max[i])}°</b> ${round(d.temperature_2m_min[i])}°</span>
        </li>`;
    });
    return `<header class="place">Previsão</header><ul class="list">${rows.join("")}</ul>`;
  },

  river({ river, config, widget }) {
    const cfg = config.river;
    if (!cfg) {
      return `
        <header class="place">Nível do rio</header>
        <p class="muted small">Escolha uma estação em Configurações (ícone do AppClima na bandeja).</p>`;
    }
    const header = `
      <header class="row">
        <span class="place">${esc(cfg.river || cfg.name)}</span>
        <span class="muted small">${esc(cfg.river ? cfg.name : "")}</span>
      </header>`;
    if (!river || river.code !== cfg.code) return header + loading;
    if (river.error) return `${header}<p class="muted small">⚠️ ${esc(river.error)}</p>`;

    const readings = river.readings;
    const [lastTime, last] = readings.at(-1);
    const lastDate = new Date(lastTime);
    const status =
      cfg.flood_cm != null && last >= cfg.flood_cm
        ? ["danger", "Inundação"]
        : cfg.alert_cm != null && last >= cfg.alert_cm
          ? ["warn", "Alerta"]
          : null;
    const ageHours = (Date.now() - lastDate) / 3.6e6;

    return `
      ${header}
      <div class="row big">
        <span class="temp ${status ? status[0] : ""}">${(last / 100).toFixed(2)}<small> m</small></span>
        ${status ? `<span class="badge ${status[0]}">${status[1]}</span>` : ""}
      </div>
      <p class="label small">${trend(readings)}</p>
      ${widget?.full_chart ? riverChart(readings, cfg) : sparkline(readings, cfg)}
      <footer class="row small muted">
        <span>${ageHours > 3 ? "⚠️ " : ""}Leitura ${lastTime.slice(11, 16)} (${lastDate.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" })})</span>
        ${cfg.alert_cm != null ? `<span>Alerta ${(cfg.alert_cm / 100).toFixed(2)} m</span>` : ""}
      </footer>`;
  },
};

// ---------- Radar ----------
// Radar da RainViewer (zoom máximo 7) sobre mapa base cinza da Esri (zoom 8), centrado no local.
// Opções do widget: view = [largura, altura] em tiles do zoom 7 (1 tile ≈ 270 km no RS),
// map_style = "Dark" | "Light", all_frames = true para animar (painel).

const RADAR_ZOOM = 7;
const BASE_ZOOM = 8;

const fmtTime = (unix) =>
  new Date(unix * 1000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });

/** Tiles de uma camada cobrindo a janela `view` (em tiles do zoom 7) em volta de lat/lon. */
function tileLayer(lat, lon, z, view, url, cls = "") {
  const n = 2 ** z;
  const scale = 2 ** (z - RADAR_ZOOM);
  const [vw, vh] = [view[0] * scale, view[1] * scale];
  const r = (lat * Math.PI) / 180;
  const xf = ((lon + 180) / 360) * n;
  const yf = ((1 - Math.log(Math.tan(r) + 1 / Math.cos(r)) / Math.PI) / 2) * n;
  const [x0, y0] = [xf - vw / 2, yf - vh / 2];
  let html = "";
  for (let ty = Math.floor(y0); ty <= Math.floor(y0 + vh); ty++) {
    for (let tx = Math.floor(x0); tx <= Math.floor(x0 + vw); tx++) {
      // +1px evita frestas entre tiles por arredondamento.
      const style = `left:${((tx - x0) / vw) * 100}%;top:${((ty - y0) / vh) * 100}%;width:calc(${100 / vw}% + 1px);height:calc(${100 / vh}% + 1px)`;
      html += `<img src="${url(z, ((tx % n) + n) % n, ty)}" style="${style}" alt="" draggable="false">`;
    }
  }
  return `<div class="tiles ${cls}">${html}</div>`;
}

renderers.radar = ({ radar, config, widget }) => {
  const frames = radar?.frames ?? [];
  const last = frames.at(-1);
  const header = `
    <header class="row">
      <span class="place">Radar</span>
      <span class="muted small radar-time">${last ? fmtTime(last.time) : ""}</span>
    </header>`;
  if (!last) return header + loading;

  const { lat, lon } = config.location;
  const view = widget?.view ?? [1.2, 0.85];
  const style = widget?.map_style === "Light" ? "Light" : "Dark";
  const shown = widget?.all_frames ? frames : [last];
  const base = tileLayer(lat, lon, BASE_ZOOM, view, (z, x, y) =>
    `https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_${style}_Gray_Base/MapServer/tile/${z}/${y}/${x}`, "base");
  const layers = shown
    .map((f, i) => {
      const tiles = tileLayer(lat, lon, RADAR_ZOOM, view, (z, x, y) =>
        `${radar.host}${f.path}/256/${z}/${x}/${y}/2/1_1.png`);
      return `<div class="radar-frame${i === shown.length - 1 ? " on" : ""}" data-time="${f.time}">${tiles}</div>`;
    })
    .join("");
  const widthKm = (view[0] * 40075 * Math.cos((lat * Math.PI) / 180)) / 2 ** RADAR_ZOOM;
  const barKm = widthKm > 400 ? 100 : 50;
  return `
    ${header}
    <div class="radar-map" style="aspect-ratio:${view[0]}/${view[1]}">
      ${base}${layers}
      <span class="radar-pin" title="${esc(config.location.name)}"></span>
      <span class="radar-scale" style="width:${(barKm / widthKm) * 100}%" data-km="${barKm} km"></span>
      <span class="radar-credit">Mapa © Esri · Radar RainViewer</span>
    </div>`;
};

/** Variação nas últimas 6 h: seta, texto e quantos cm. */
function trend(readings) {
  const [lastTime, last] = readings.at(-1);
  const since = new Date(lastTime) - 6 * 3.6e6;
  const base = readings.find(([t]) => new Date(t) >= since) ?? readings[0];
  const delta = last - base[1];
  if (Math.abs(delta) < 2) return "→ Estável nas últimas 6 h";
  const cm = Math.abs(Math.round(delta));
  return delta > 0 ? `↑ Subindo ${cm} cm em 6 h` : `↓ Descendo ${cm} cm em 6 h`;
}

/** Gráfico de linha das últimas 48 h, com as cotas de alerta e inundação tracejadas. */
function riverChart(readings, cfg) {
  const points = readings.map(([t, v]) => [new Date(t).getTime(), v / 100]);
  const values = points.map(([, v]) => v);
  const [min, max] = [Math.min(...values), Math.max(...values)];
  const marks = [
    { value: cfg.alert_cm != null ? cfg.alert_cm / 100 : null, cls: "warn" },
    { value: cfg.flood_cm != null ? cfg.flood_cm / 100 : null, cls: "danger" },
  ];
  return `
    ${lineChart([{ points, cls: "s1" }], { unit: " m", decimals: 2, marks, height: 170, width: 360 })}
    <p class="small muted">No período: mínima ${min.toFixed(2)} m · máxima ${max.toFixed(2)} m · variação ${((max - min) * 100).toFixed(0)} cm</p>`;
}

function sparkline(readings, cfg) {
  const W = 200;
  const H = 36;
  const values = readings.map(([, v]) => v);
  let min = Math.min(...values);
  let max = Math.max(...values);
  const span = Math.max(max - min, 10);
  // As cotas só entram na escala se estiverem perto do nível atual; senão achatariam a linha.
  const marks = [
    [cfg.alert_cm, "warn"],
    [cfg.flood_cm, "danger"],
  ].filter(([v]) => v != null && v > min - span && v < max + span);
  for (const [v] of marks) {
    min = Math.min(min, v);
    max = Math.max(max, v);
  }
  const range = Math.max(max - min, 10);
  const t0 = new Date(readings[0][0]).getTime();
  const t1 = Math.max(new Date(readings.at(-1)[0]).getTime(), t0 + 1);
  const x = (t) => ((new Date(t).getTime() - t0) / (t1 - t0)) * W;
  const y = (v) => H - 2 - ((v - min) / range) * (H - 4);
  const points = readings.map(([t, v]) => `${x(t).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
  const lines = marks
    .map(([v, cls]) => `<line class="mark ${cls}" x1="0" x2="${W}" y1="${y(v)}" y2="${y(v)}" />`)
    .join("");
  return `
    <svg class="spark" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
      ${lines}
      <polyline points="${points}" />
    </svg>`;
}
