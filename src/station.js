// Aba "Estação": estação automática da Defesa Civil RS mais próxima (preferida) ou,
// fora do alcance dela, observações do aeroporto mais próximo (METAR) e chuva medida pela ANA.
// Busca os dados só quando a aba é aberta, ao trocar o período ou ao clicar em Atualizar.
import { invoke } from "@tauri-apps/api/core";
import { h } from "./settings.js";
import { lineChart, legend, setDefaultChartWidth } from "./chart.js";

const PERIODS = [
  [24, "24 h"],
  [48, "48 h"],
  [168, "7 dias"],
];

const COVER = {
  CAVOK: "Céu limpo (CAVOK)",
  SKC: "Céu limpo",
  CLR: "Céu limpo",
  NSC: "Sem nuvens significativas",
  NCD: "Sem nuvens detectadas",
  FEW: "Poucas nuvens",
  SCT: "Nuvens esparsas",
  BKN: "Nublado",
  OVC: "Encoberto",
  OVX: "Céu obscurecido",
};
const COMPASS = ["N", "NE", "L", "SE", "S", "SO", "O", "NO"];

const fmt = (v, d = 0) =>
  v == null || !Number.isFinite(v)
    ? "–"
    : v.toLocaleString("pt-BR", { minimumFractionDigits: d, maximumFractionDigits: d });
const avg = (a) => (a.length ? a.reduce((s, v) => s + v, 0) / a.length : null);
const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const kmh = (kt) => (num(kt) == null ? null : kt * 1.852);
const fmtHour = (ms) =>
  new Date(ms).toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });

/** Umidade relativa (%) pela temperatura e ponto de orvalho (fórmula de Magnus). */
function humidity(t, td) {
  if (num(t) == null || num(td) == null) return null;
  const e = (x) => Math.exp((17.625 * x) / (243.04 + x));
  return Math.min(100, (100 * e(td)) / e(t));
}

function visibility(v) {
  if (v === "6+" || (num(v) != null && v >= 6)) return "≥ 10 km";
  if (num(v) == null) return "–";
  return `${fmt(v * 1.609, 1)} km`;
}

function wind(o) {
  const speed = kmh(o.wspd);
  if (speed == null) return "–";
  if (speed < 1) return "Calmo";
  const dir = num(o.wdir) != null ? COMPASS[Math.round(o.wdir / 45) % 8] : "variável";
  const gust = kmh(o.wgst) != null ? ` (rajada ${fmt(kmh(o.wgst))})` : "";
  return `${dir} ${fmt(speed)} km/h${gust}`;
}

const tile = (label, value, extra = "") =>
  `<div class="tile"><span class="muted small">${label}</span><strong>${value}</strong>${extra ? `<span class="muted small">${extra}</span>` : ""}</div>`;

function esc(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
}

function renderMetar(m) {
  if (m.error) return `<p class="error">⚠️ ${esc(m.error)}</p>`;
  const { station, obs } = m;
  const last = obs.at(-1);
  const pts = (key, f = (v) => v) =>
    obs.filter((o) => num(o[key]) != null).map((o) => [o.t * 1000, f(o[key])]);
  const temps = obs.map((o) => num(o.temp)).filter((v) => v != null);
  const hums = obs.map((o) => humidity(o.temp, o.dewp)).filter((v) => v != null);
  const press = obs.map((o) => num(o.altim)).filter((v) => v != null);
  const winds = obs.map((o) => kmh(o.wspd)).filter((v) => v != null);
  const gusts = obs.map((o) => kmh(o.wgst)).filter((v) => v != null);
  const minT = obs.filter((o) => num(o.temp) != null).reduce((a, b) => (b.temp < a.temp ? b : a), obs[0]);
  const maxT = obs.filter((o) => num(o.temp) != null).reduce((a, b) => (b.temp > a.temp ? b : a), obs[0]);
  const tempSeries = [
    { points: pts("temp"), cls: "s1", label: "Temperatura" },
    { points: pts("dewp"), cls: "s2", label: "Ponto de orvalho" },
  ];
  const windSeries = [
    { points: pts("wspd", kmh), cls: "s1", label: "Vento médio" },
    { points: pts("wgst", kmh), cls: "s3", label: "Rajada" },
  ];

  return `
    <p class="muted small">
      ${esc(station.name)} (${esc(station.id)}) · ${fmt(station.distance_km)} km daqui ·
      observação de ${fmtHour(last.t * 1000)} · ${obs.length} boletins no período
    </p>
    <div class="tiles">
      ${tile("Temperatura", `${fmt(num(last.temp))} °C`)}
      ${tile("Ponto de orvalho", `${fmt(num(last.dewp))} °C`)}
      ${tile("Umidade", `${fmt(humidity(last.temp, last.dewp))} %`)}
      ${tile("Vento", wind(last))}
      ${tile("Pressão", `${fmt(num(last.altim))} hPa`)}
      ${tile("Visibilidade", visibility(last.visib))}
      ${tile("Céu", esc(COVER[last.cover] ?? last.cover ?? "–"))}
    </div>
    <h3>No período</h3>
    <div class="tiles">
      ${tile("Temperatura média", `${fmt(avg(temps), 1)} °C`)}
      ${tile("Mínima", `${fmt(num(minT?.temp))} °C`, minT ? fmtHour(minT.t * 1000) : "")}
      ${tile("Máxima", `${fmt(num(maxT?.temp))} °C`, maxT ? fmtHour(maxT.t * 1000) : "")}
      ${tile("Umidade média", `${fmt(avg(hums))} %`)}
      ${tile("Pressão", press.length ? `${fmt(Math.min(...press))}–${fmt(Math.max(...press))} hPa` : "–")}
      ${tile("Vento médio", `${fmt(avg(winds))} km/h`, gusts.length ? `rajada máx. ${fmt(Math.max(...gusts))} km/h` : "")}
    </div>
    <div class="charts">
      <div>
        <h3>Temperatura e ponto de orvalho</h3>
        ${legend(tempSeries)}
        ${lineChart(tempSeries, { unit: "°", tipUnit: " °C", tipDecimals: 1 })}
      </div>
      <div>
        <h3>Umidade relativa</h3>
        ${lineChart([{ points: obs.map((o) => [o.t * 1000, humidity(o.temp, o.dewp)]), cls: "s4" }], { unit: "%", height: 140, max: 100, tipUnit: " %" })}
      </div>
      <div>
        <h3>Pressão</h3>
        ${lineChart([{ points: pts("altim"), cls: "s5" }], { unit: "", height: 140, tipUnit: " hPa" })}
      </div>
      <div>
        <h3>Vento</h3>
        ${legend(windSeries)}
        ${lineChart(windSeries, { unit: "", height: 140, tipUnit: " km/h" })}
      </div>
    </div>
    <details>
      <summary class="small muted">Último boletim METAR (texto original)</summary>
      <code class="raw">${esc(last.raw)}</code>
    </details>`;
}

function renderRain(r) {
  if (r.error) return `<p class="error">⚠️ ${esc(r.error)}</p>`;
  // Soma os intervalos de 15 min em totais por hora.
  const hourly = new Map();
  for (const [t, mm] of r.series) {
    const key = t.slice(0, 13);
    hourly.set(key, (hourly.get(key) ?? 0) + mm);
  }
  const points = [...hourly].map(([k, v]) => [new Date(`${k}:30:00`).getTime(), v]);
  const total = points.reduce((s, [, v]) => s + v, 0);
  const wettest = points.reduce((a, b) => (b[1] > a[1] ? b : a), points[0]);
  const last = r.series.at(-1);
  return `
    <p class="muted small">
      ${esc(r.station.name)} · ${esc(r.station.city)} · ${fmt(r.station.distance_km)} km daqui ·
      última leitura ${fmtHour(new Date(last[0]).getTime())}
    </p>
    <div class="charts pair">
    <div>
    <div class="tiles">
      ${tile("Chuva no período", `${fmt(total, 1)} mm`)}
      ${tile("Hora mais chuvosa", wettest && wettest[1] > 0 ? `${fmt(wettest[1], 1)} mm` : "–", wettest && wettest[1] > 0 ? fmtHour(wettest[0]) : "")}
    </div>
    </div>
    <div>
    ${lineChart([{ points, cls: "s1" }], { bars: true, unit: "", decimals: 1, height: 140, tipUnit: " mm" })}
    <p class="muted small">Milímetros por hora.</p>
    </div>
    </div>`;
}

// ---------- Defesa Civil RS ----------
// Unidades da API: °C, %, hPa, vento km/h, chuva mm, radiação W/m², rio em metros de cota.

const RIVER_ALARM = [
  ["Normalidade", "ok"],
  ["Atenção", "attention"],
  ["Alerta", "warn"],
  ["Inundação", "danger"],
];

const val = (o) => num(o?.value);

function trendArrow(t, eps = 0.05) {
  if (num(t) == null || Math.abs(t) < eps) return "→ estável";
  return t > 0 ? "↑ subindo" : "↓ caindo";
}

function renderDC(dc) {
  const s = dc.station;
  const d = s.data ?? {};
  const has = s.filter?.relacao ?? {};
  const items = dc.items;
  const ms = (it) => new Date(it.ts).getTime();
  const series = (key) => items.filter((it) => num(it[key]) != null).map((it) => [ms(it), it[key]]);
  const pick = (key) => items.map((it) => num(it[key])).filter((v) => v != null);

  const temps = items.filter((it) => num(it.temp_media) != null);
  const minT = temps.reduce((a, b) => (b.temp_media < a.temp_media ? b : a), temps[0]);
  const maxT = temps.reduce((a, b) => (b.temp_media > a.temp_media ? b : a), temps[0]);
  const rainTotal = pick("chuva_mm").reduce((a, b) => a + b, 0);
  const press = pick("pres_atmos");
  const gusts = pick("vento_vel_max");
  const dir = val(d.vento?.direcao);
  const windNow = val(d.vento?.velocidade_media);
  // Algumas estações dizem medir o rio mas não mandam o valor: só mostra se houver dado.
  const riverSeries = series("rio_nivel");
  const showRiver = has.tem_nivel_do_rio && (val(d.rio?.rio_nivel) != null || riverSeries.length > 0);
  const alarm = d.rio?.rio_alarmes?.inundacao;
  const alarmInfo = alarm?.ativo?.value ? RIVER_ALARM[val(alarm.status)] : null;

  const tempSeries = [
    { points: series("temp_media"), cls: "s1", label: "Temperatura" },
    { points: series("sens_termica"), cls: "s2", label: "Sensação térmica" },
  ];
  const windSeries = [
    { points: series("vento_vel_med"), cls: "s1", label: "Vento médio" },
    { points: series("vento_vel_max"), cls: "s3", label: "Rajada" },
  ];

  return `
    <p class="muted small">
      ${esc(s.name?.general)} (${esc(s.codigo)}) · Defesa Civil RS · ${fmt(s.distance_km)} km daqui ·
      atualizado ${fmtHour(new Date(s.timestamp).getTime())}
    </p>
    <div class="tiles">
      ${tile("Temperatura", `${fmt(val(d.temperatura?.atual), 1)} °C`, trendArrow(val(d.temperatura?.tendencia)))}
      ${has.tem_sensacao_termica ? tile("Sensação térmica", `${fmt(val(d.senstermica?.atual), 1)} °C`) : ""}
      ${has.tem_umidade ? tile("Umidade", `${fmt(val(d.umidade?.atual))} %`) : ""}
      ${has.tem_vento ? tile("Vento", windNow != null && windNow < 1 ? "Calmo" : `${dir != null ? COMPASS[Math.round(dir / 45) % 8] + " " : ""}${fmt(windNow)} km/h`, `rajada ${fmt(val(d.vento?.velocidade_maxima))} km/h`) : ""}
      ${has.tem_pressao_atmosferica ? tile("Pressão", `${fmt(val(d.pressaoatmos?.atual))} hPa`, trendArrow(val(d.pressaoatmos?.tendencia), 0.2)) : ""}
      ${tile("Radiação solar", `${fmt(val(d.radiacaosolar?.atual))} W/m²`)}
      ${has.tem_chuva_acumulada ? tile("Chuva", `${fmt(val(d.chuva?.acumulado?.h024), 1)} mm em 24 h`, `1 h: ${fmt(val(d.chuva?.acumulado?.h001), 1)} · 7 dias: ${fmt(val(d.chuva?.acumulado?.h168), 1)} mm`) : ""}
      ${showRiver ? tile("Rio (cota)", `${fmt(val(d.rio?.rio_nivel), 2)} m`, alarmInfo ? `<span class="badge ${alarmInfo[1]}">${alarmInfo[0]}</span>` : trendArrow(val(d.rio?.rio_nivel_tendencia), 0.01)) : ""}
    </div>
    <div class="tile-groups">
    <div>
    <h3>Hoje</h3>
    <div class="tiles">
      ${tile("Média", `${fmt(val(d.temperatura?.historico?.diaatual?.media), 1)} °C`, `ontem ${fmt(val(d.temperatura?.historico?.diaanterior?.media), 1)} °C`)}
      ${tile("Máxima", `${fmt(val(d.temperatura?.historico?.diaatual?.maxima), 1)} °C`)}
      ${tile("Mínima", `${fmt(val(d.temperatura?.historico?.diaatual?.minima), 1)} °C`)}
      ${has.tem_umidade ? tile("Umidade média", `${fmt(val(d.umidade?.historico?.diaatual?.media))} %`) : ""}
    </div>
    </div>
    <div>
    <h3>No período</h3>
    <div class="tiles">
      ${tile("Temperatura média", `${fmt(avg(pick("temp_media")), 1)} °C`)}
      ${tile("Mínima", `${fmt(num(minT?.temp_media), 1)} °C`, minT ? fmtHour(ms(minT)) : "")}
      ${tile("Máxima", `${fmt(num(maxT?.temp_media), 1)} °C`, maxT ? fmtHour(ms(maxT)) : "")}
      ${tile("Umidade média", `${fmt(avg(pick("umid_rel")))} %`)}
      ${tile("Chuva", `${fmt(rainTotal, 1)} mm`)}
      ${press.length ? tile("Pressão", `${fmt(Math.min(...press))}–${fmt(Math.max(...press))} hPa`) : ""}
      ${gusts.length ? tile("Rajada máxima", `${fmt(Math.max(...gusts))} km/h`) : ""}
    </div>
    </div>
    </div>
    <p class="muted small">Gráficos com médias por hora (por 6 h no período de 7 dias).</p>
    <div class="charts">
      <div>
        <h3>Temperatura e sensação térmica</h3>
        ${legend(tempSeries)}
        ${lineChart(tempSeries, { unit: "°", tipUnit: " °C", tipDecimals: 1 })}
      </div>
      <div>
        <h3>Umidade relativa</h3>
        ${lineChart([{ points: series("umid_rel"), cls: "s4" }], { unit: "%", height: 140, max: 100, tipUnit: " %" })}
      </div>
      <div>
        <h3>Chuva</h3>
        ${lineChart([{ points: series("chuva_mm"), cls: "s1" }], { bars: true, decimals: 1, unit: "", height: 130, tipUnit: " mm" })}
      </div>
      <div>
        <h3>Pressão</h3>
        ${lineChart([{ points: series("pres_atmos"), cls: "s5" }], { height: 140, tipUnit: " hPa", tipDecimals: 1 })}
      </div>
      <div>
        <h3>Vento (km/h)</h3>
        ${legend(windSeries)}
        ${lineChart(windSeries, { height: 140, tipUnit: " km/h", tipDecimals: 1 })}
      </div>
      ${showRiver ? `<div><h3>Nível do rio (cota, m)</h3>${lineChart([{ points: riverSeries, cls: "s1" }], { decimals: 2, height: 140, tipUnit: " m" })}</div>` : ""}
    </div>`;
}

/** Cria a aba dentro de `root`. Devolve `load()` para buscar os dados. */
export function createStationTab(root) {
  let hours = 24;
  let loading = false;
  const body = h("div", { class: "station-body" }, h("p", { class: "muted" }, "Carregando…"));
  const buttons = PERIODS.map(([value, label]) =>
    h("button", { type: "button", "aria-pressed": String(value === hours), onclick: () => setPeriod(value) }, label),
  );
  const refreshBtn = h("button", { type: "button", onclick: () => load() }, "Atualizar");

  function setPeriod(value) {
    hours = value;
    for (const [i, [v]] of PERIODS.entries()) buttons[i].setAttribute("aria-pressed", String(v === hours));
    load();
  }

  async function load() {
    if (loading) return;
    loading = true;
    refreshBtn.disabled = true;
    body.style.opacity = "0.5";
    try {
      const data = await invoke("station_data", { hours });
      // Gráficos desenhados na largura do cartão (32 px = padding do cartão).
      // Colunas da grade .charts (app.css).
      const columns = innerWidth >= 1600 ? 3 : innerWidth >= 1100 ? 2 : 1;
      setDefaultChartWidth((body.clientWidth - 34 - (columns - 1) * 24) / columns);
      body.innerHTML =
        data.source === "defesacivil"
          ? `
        <section class="card">
          <h2>Estação meteorológica</h2>
          ${renderDC(data.dc)}
        </section>
        <p class="muted small">
          Dados da Rede Hidrometeorológica da Defesa Civil do RS (estação automática mais próxima, até 80 km).
        </p>`
          : `
        <section class="card">
          <h2>Estação meteorológica</h2>
          ${renderMetar(data.metar)}
        </section>
        <section class="card">
          <h2>Chuva medida (ANA)</h2>
          ${renderRain(data.rain)}
        </section>
        <p class="muted small">
          Sem dados da Defesa Civil RS por aqui (${esc(data.dc_error)}). Por isso aparecem as observações
          do aeroporto mais próximo que está reportando (METAR, via aviationweather.gov) e a chuva da ANA.
        </p>`;
    } catch (e) {
      console.error(e);
      body.innerHTML = `<p class="error">⚠️ Não foi possível carregar a estação. Tente de novo em alguns minutos com o botão Atualizar.</p>`;
    } finally {
      loading = false;
      refreshBtn.disabled = false;
      body.style.opacity = "";
    }
  }

  root.replaceChildren(h("div", { class: "periods" }, h("span", { class: "muted small" }, "Período:"), buttons, refreshBtn), body);
  return { load };
}
