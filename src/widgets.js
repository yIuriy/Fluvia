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

/** Caixa de erro: mensagem amigável do backend (sem URL), com ícone. */
const errorBox = (msg) => `<p class="error-box small"><span aria-hidden="true">⚠️</span><span>${esc(msg)}</span></p>`;

export const renderers = {
  temperature({ weather, config }) {
    const c = weather?.current;
    if (!c) return loading;
    const [icon, label] = wmo(c.weather_code);
    const hora = c.time ? c.time.slice(11, 16) : "";
    return `
      <header class="row">
        <span class="place" title="${esc(config.location.name)}">${esc(config.location.name)}</span>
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

  /** Painel: agora e a semana no mesmo cartão. */
  overview({ weather, config }) {
    const { current: c, daily: d } = weather ?? {};
    const place = `<span class="place" title="${esc(config.location.name)}">${esc(config.location.name)}</span>`;
    if (!c || !d) return place + loading;
    const [icon, label] = wmo(c.weather_code);
    const days = d.time.map((t, i) => {
      const [dayIcon, dayLabel] = wmo(d.weather_code[i]);
      const name =
        i === 0 ? "hoje" : new Date(`${t}T12:00`).toLocaleDateString("pt-BR", { weekday: "short" }).replace(".", "");
      const rain = d.precipitation_probability_max[i];
      return `
        <li>
          <span class="muted">${name}</span>
          <span class="icon" role="img" aria-label="${dayLabel}" title="${dayLabel}">${dayIcon}</span>
          <b>${round(d.temperature_2m_max[i])}°</b>
          <span class="muted">${round(d.temperature_2m_min[i])}°</span>
          <span class="rain" title="Chance de chuva">${rain >= 20 ? `${round(rain)}%` : ""}</span>
        </li>`;
    });
    return `
      <div class="now">
        ${place}
        <div class="row big"><span class="icon">${icon}</span><span class="temp">${round(c.temperature_2m)}°</span></div>
        <p class="label">${label}, sensação ${round(c.apparent_temperature)}°</p>
        <p class="label muted">Umidade ${round(c.relative_humidity_2m)}% · vento ${round(c.wind_speed_10m)} km/h</p>
      </div>
      <ul class="week">${days.join("")}</ul>`;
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
        <p class="muted small">${
          config.auto_station
            ? "Procurando a estação mais próxima com dados. Se a ANA estiver fora do ar, o app tenta de novo na próxima atualização."
            : "Nenhuma estação escolhida. Escolha uma em Configurações › Rio."
        }</p>`;
    }
    const full = widget?.full_chart;
    // No Painel, o lugar do nome da estação é do seletor de período; ele vai para o rodapé.
    const header = full
      ? `<header class="row"><span class="place" title="${esc(cfg.river || cfg.name)}">${esc(cfg.river || cfg.name)}</span></header>`
      : `
      <header class="row">
        <span class="place" title="${esc(cfg.river || cfg.name)}">${esc(cfg.river || cfg.name)}</span>
        <span class="muted small" title="${esc(cfg.river ? cfg.name : "")}">${esc(cfg.river ? cfg.name : "")}</span>
      </header>`;
    if (!river || river.code !== cfg.code) return header + loading;
    if (river.error) return header + errorBox(river.error);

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
        <span class="temp ${status ? status[0] : ""}">${fmt(last / 100, 2)}<small> m</small></span>
        ${status ? `<span class="badge ${status[0]}">${status[1]}</span>` : ""}
      </div>
      <p class="label${full ? "" : " small"}">${trend(readings)}</p>
      ${full ? `<div class="river-chart"></div>${riverRange(readings)}` : sparkline(readings, cfg)}
      ${full && river.notice ? `<p class="notice small">${esc(river.notice)}</p>` : ""}
      <footer class="row small muted">
        <span${!full && river.notice ? ` title="${esc(river.notice)}"` : ""}>${ageHours > 3 || river.notice ? "⚠️ " : ""}Leitura ${lastTime.slice(11, 16)} (${lastDate.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" })})${full && cfg.river ? ` · ${esc(cfg.name)}` : ""}</span>
        ${cfg.alert_cm != null ? `<span>Alerta ${fmt(cfg.alert_cm / 100, 2)} m</span>` : ""}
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
function tileLayer(lat, lon, z, view, url, cls = "", attr = "src") {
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
      html += `<img ${attr}="${url(z, ((tx % n) + n) % n, ty)}" style="${style}" alt="" draggable="false">`;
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
      // Só o quadro atual carrega já; os outros (data-src) esperam o clique em "Animar".
      const attr = i === shown.length - 1 ? "src" : "data-src";
      const tiles = tileLayer(lat, lon, RADAR_ZOOM, view, (z, x, y) =>
        `${radar.host}${f.path}/${widget?.tile_px > 256 ? 512 : 256}/${z}/${x}/${y}/2/1_1.png`, "", attr);
      return `<div class="radar-frame${i === shown.length - 1 ? " on" : ""}" data-time="${f.time}">${tiles}</div>`;
    })
    .join("");
  const widthKm = (view[0] * 40075 * Math.cos((lat * Math.PI) / 180)) / 2 ** RADAR_ZOOM;
  const barKm = widthKm > 700 ? 200 : widthKm > 400 ? 100 : 50;
  const pin = `<span class="radar-pin" title="${esc(config.location.name)}"></span>`;
  if (widget?.cover) {
    // O mapa cobre o cartão todo; escala e créditos ficam presos ao cartão, não ao mapa cortado.
    return `
      <div class="radar-map" style="--ratio:${view[0] / view[1]}">${base}${layers}${pin}</div>
      ${header}
      <span class="radar-scale" style="--ratio:${view[0] / view[1]};--part:${barKm / widthKm}" data-km="${barKm} km"></span>
      <span class="radar-credit">Mapa © Esri · Radar RainViewer</span>`;
  }
  return `
    ${header}
    <div class="radar-map" style="aspect-ratio:${view[0]}/${view[1]}">
      ${base}${layers}
      ${pin}
      <span class="radar-scale" style="width:${(barKm / widthKm) * 100}%" data-km="${barKm} km"></span>
      <span class="radar-credit">Mapa © Esri · Radar RainViewer</span>
    </div>`;
};

// ---------- Estação meteorológica ----------
// Mesmos dados da aba Estação (últimas 24 h): Defesa Civil RS ou, fora dela, METAR do aeroporto.

const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const val = (o) => num(o?.value);
const COMPASS = ["N", "NE", "L", "SE", "S", "SO", "O", "NO"];
const fmt = (v, d = 0) =>
  v == null ? "–" : v.toLocaleString("pt-BR", { minimumFractionDigits: d, maximumFractionDigits: d });
const hhmm = (ms) => new Date(ms).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
const windText = (kmh, dir) =>
  kmh == null ? "–" : kmh < 1 ? "calmo" : `${dir != null ? COMPASS[Math.round(dir / 45) % 8] + " " : ""}${fmt(kmh)} km/h`;
const arrow = (t, eps) => (num(t) == null || Math.abs(t) < eps ? "→" : t > 0 ? "↑" : "↓");

/** Umidade relativa (%) pela temperatura e ponto de orvalho (fórmula de Magnus). */
function humidity(t, td) {
  if (num(t) == null || num(td) == null) return null;
  const e = (x) => Math.exp((17.625 * x) / (243.04 + x));
  return Math.min(100, (100 * e(td)) / e(t));
}

function stationLayout({ name, temp, tempTrend, rows, points, footer }) {
  const chart = points.length
    ? lineChart([{ points, cls: "s1" }], {
        unit: "°",
        tipUnit: " °C",
        tipDecimals: 1,
        height: 40,
        width: 232,
        compact: true,
      })
    : "";
  return `
    <header class="row">
      <span class="place" title="${esc(name)}">${esc(name)}</span>
      <span class="muted small">Estação</span>
    </header>
    <div class="row big">
      <span class="temp">${fmt(temp, 1)}°</span>
      <span class="muted small">${tempTrend}</span>
    </div>
    <div class="station-grid small">${rows.map(([label, value]) => `<span>${label} ${value}</span>`).join("")}</div>
    ${chart}
    <footer class="row small muted">${footer}</footer>`;
}

renderers.station = ({ station }) => {
  if (!station) return `<header class="place">Estação</header>${loading}`;

  if (station.source === "defesacivil") {
    const s = station.dc.station;
    const d = s.data ?? {};
    const has = s.filter?.relacao ?? {};
    const points = station.dc.items
      .filter((it) => num(it.temp_media) != null)
      .map((it) => [new Date(it.ts).getTime(), it.temp_media]);
    const rows = [];
    if (has.tem_umidade) rows.push(["💧", `${fmt(val(d.umidade?.atual))}%`]);
    if (has.tem_vento) rows.push(["💨", windText(val(d.vento?.velocidade_media), val(d.vento?.direcao))]);
    if (has.tem_pressao_atmosferica) rows.push(["⏱", `${fmt(val(d.pressaoatmos?.atual))} hPa`]);
    if (has.tem_chuva_acumulada) rows.push(["🌧", `${fmt(val(d.chuva?.acumulado?.h024), 1)} mm/24 h`]);
    return stationLayout({
      name: s.name?.general ?? s.codigo,
      temp: val(d.temperatura?.atual),
      tempTrend: `${arrow(val(d.temperatura?.tendencia), 0.05)} sensação ${fmt(val(d.senstermica?.atual), 1)}°`,
      rows,
      points,
      footer: `<span>Defesa Civil RS · ${fmt(s.distance_km)} km</span><span>${hhmm(new Date(s.timestamp).getTime())}</span>`,
    });
  }

  const m = station.metar;
  if (!m || m.error) {
    return `<header class="place">Estação</header>${errorBox(m?.error ?? "Sem estação meteorológica com dados por perto.")}`;
  }
  const last = m.obs.at(-1);
  const kmh = (kt) => (num(kt) == null ? null : kt * 1.852);
  return stationLayout({
    name: m.station.name,
    temp: num(last.temp),
    tempTrend: `orvalho ${fmt(num(last.dewp))}°`,
    rows: [
      ["💧", `${fmt(humidity(last.temp, last.dewp))}%`],
      ["💨", windText(kmh(last.wspd), num(last.wdir))],
      ["⏱", `${fmt(num(last.altim))} hPa`],
    ],
    points: m.obs.filter((o) => num(o.temp) != null).map((o) => [o.t * 1000, o.temp]),
    footer: `<span>Aeroporto ${esc(m.station.id)} · ${fmt(m.station.distance_km)} km</span><span>${hhmm(last.t * 1000)}</span>`,
  });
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
function riverPoints(readings, cfg) {
  return {
    points: readings.map(([t, v]) => [new Date(t).getTime(), v / 100]),
    marks: [
      { value: cfg.alert_cm != null ? cfg.alert_cm / 100 : null, cls: "warn" },
      { value: cfg.flood_cm != null ? cfg.flood_cm / 100 : null, cls: "danger" },
    ],
  };
}

/** Gráfico do Painel no tamanho exato do espaço que tem; com eixos quando há altura para eles. */
export function riverChart(readings, cfg, width, height) {
  const { points, marks } = riverPoints(readings, cfg);
  return lineChart([{ points, cls: "s1" }], { unit: " m", decimals: 2, marks, width, height, compact: height < 150, area: true });
}

function riverRange(readings) {
  const values = readings.map(([, v]) => v / 100);
  return `<p class="label muted">De ${fmt(Math.min(...values), 2)} a ${fmt(Math.max(...values), 2)} m no período</p>`;
}

/** Gráfico compacto, sem eixos (widget); o tooltip mostra hora e valor. */
function sparkline(readings, cfg) {
  const { points, marks } = riverPoints(readings, cfg);
  return lineChart([{ points, cls: "s1" }], { unit: " m", decimals: 2, marks, height: 40, width: 212, compact: true });
}
