// Janela principal: abas "Painel" (as informações dos widgets, maiores), "Estação"
// (observações e gráficos) e "Configurações".
// Só existe enquanto está aberta: fechar destrói a janela e libera a memória.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { renderers, riverChart } from "./widgets.js";
import { buildSettings, h } from "./settings.js";
import { createStationTab } from "./station.js";
import { enableChartHover } from "./chart.js";
import { renderAlerts } from "./alerts.js";
import "./settings.css";
import "./app.css";

const TABS = [
  ["painel", "Painel"],
  ["estacao", "Estação"],
  ["config", "Configurações"],
];

const RIVER_PERIODS = [
  [24, "24 h"],
  [48, "48 h"],
  [168, "7 dias"],
  [720, "30 dias"],
];

export async function startApp() {
  // Esta janela não usa o tema dos widgets (fundo transparente).
  document.getElementById("theme").remove();
  document.getElementById("custom-css").remove();
  document.documentElement.classList.add("settings-page");
  const root = document.getElementById("app");
  root.className = "app";
  // Passar o mouse num gráfico mostra hora e valor exatos.
  enableChartHover(root);

  // ---------- Abas ----------
  const panels = {
    painel: h("div", { class: "dash" }),
    estacao: h("div", { class: "station" }),
    config: h("div"),
  };
  const station = createStationTab(panels.estacao);
  // A aba Estação só busca dados quando é aberta (e de novo se o local mudar).
  let stationStale = true;
  const tabButtons = Object.fromEntries(
    TABS.map(([id, name]) => [
      id,
      h("button", { type: "button", role: "tab", onclick: () => showTab(id) }, name),
    ]),
  );
  // O formulário é recriado quando o config muda por fora (ex.: localização automática),
  // para um "Salvar" não desfazer a mudança.
  let settingsStale = false;
  function showTab(id) {
    if (!panels[id]) id = "painel";
    if (id === "config" && settingsStale) {
      settingsStale = false;
      buildSettings(panels.config);
    }
    if (id === "estacao" && stationStale) {
      stationStale = false;
      station.load();
    }
    for (const [key, panel] of Object.entries(panels)) {
      panel.hidden = key !== id;
      tabButtons[key].setAttribute("aria-selected", String(key === id));
    }
  }
  root.replaceChildren(
    h("nav", { class: "tabs", role: "tablist" }, Object.values(tabButtons)),
    ...Object.values(panels),
  );

  // ---------- Painel ----------
  const data = { config: await invoke("get_config"), weather: null, river: null, radar: null };
  const cards = {
    overview: h("section", { class: "card widget-overview" }),
    river: h("section", { class: "card widget-river" }),
    radar: h("section", { class: "card widget-radar" }),
  };
  const alerts = h("section", { class: "alerts", "aria-label": "Alertas" });
  const updated = h("span", { class: "muted" });
  const refreshBtn = h("button", { type: "button" }, "Atualizar agora");
  refreshBtn.addEventListener("click", async () => {
    refreshBtn.disabled = true;
    updated.textContent = "Atualizando…";
    try {
      await invoke("refresh");
    } finally {
      refreshBtn.disabled = false;
    }
  });
  panels.painel.append(
    alerts,
    h("div", { class: "dash-grid" }, Object.values(cards)),
    h("div", { class: "dash-footer" }, updated, refreshBtn),
  );

  const dark = matchMedia("(prefers-color-scheme: dark)");
  function renderDash() {
    cards.overview.innerHTML = renderers.overview(data);
    cards.river.innerHTML = renderers.river({ ...data, widget: { full_chart: true } });
    addRiverControls();
    watchRiverChart();
    drawRiverChart();
    drawRadar();
    updated.textContent = `Atualizado às ${new Date().toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })}`;
  }

  // ---------- Gráfico e radar no tamanho do cartão ----------
  // A área do mapa segue o cartão: numa tela grande aparece mais região, não um mapa esticado.
  let radarSize = [366, 262];
  function drawRadar() {
    stopRadar();
    const { clientWidth: w, clientHeight: ht } = cards.radar;
    if (w && ht) radarSize = [w, ht]; // aba escondida: mantém o último tamanho
    const tile_px = Math.max(256, Math.min(420, radarSize[0] / 2));
    const widget = {
      view: radarSize.map((px) => px / tile_px),
      tile_px,
      cover: true,
      all_frames: true,
      map_style: dark.matches ? "Dark" : "Light",
    };
    cards.radar.innerHTML = renderers.radar({ ...data, widget });
    addRadarControls();
  }
  function drawRiverChart() {
    const box = cards.river.querySelector(".river-chart");
    if (box?.clientWidth) {
      box.innerHTML = riverChart(data.river.readings, data.config.river, box.clientWidth, box.clientHeight);
    }
  }
  let resizeTimer = null;
  const onResize = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      drawRiverChart();
      // Diferença pequena o CSS resolve; animação em andamento não é interrompida.
      const { clientWidth: w, clientHeight: ht } = cards.radar;
      const changed = w && (Math.abs(w / radarSize[0] - 1) > 0.1 || Math.abs(ht / radarSize[1] - 1) > 0.1);
      if (changed && !radarTimer) drawRadar();
    }, 150);
  });
  onResize.observe(cards.radar);
  // O espaço do gráfico pode mudar sem o cartão mudar (ex.: as fontes terminam de carregar),
  // e ele é recriado a cada atualização: observa sempre o atual.
  let watched = null;
  function watchRiverChart() {
    if (watched) onResize.unobserve(watched);
    watched = cards.river.querySelector(".river-chart");
    if (watched) onResize.observe(watched);
  }

  // ---------- Período do gráfico do rio (vale também para o widget) ----------
  function addRiverControls() {
    if (!data.config.river) return;
    const current = data.config.river_hours ?? 48;
    const select = h(
      "select",
      { "aria-label": "Período do gráfico" },
      RIVER_PERIODS.map(([hours, label]) => h("option", { value: hours, selected: hours === current }, label)),
    );
    select.addEventListener("change", async () => {
      select.disabled = true; // o cartão é redesenhado quando os dados chegam
      try {
        await invoke("set_river_hours", { hours: Number(select.value) });
      } catch (e) {
        select.value = current;
        select.disabled = false;
        console.error(e);
      }
    });
    cards.river.querySelector("header")?.append(select);
  }

  // ---------- Animação do radar (só no painel) ----------
  let radarTimer = null;
  function stopRadar() {
    clearInterval(radarTimer);
    radarTimer = null;
  }
  function addRadarControls() {
    const frames = [...cards.radar.querySelectorAll(".radar-frame")];
    const label = cards.radar.querySelector(".radar-time");
    if (frames.length < 2 || !label) return;
    let i = frames.length - 1;
    const show = (k) => {
      frames[i].classList.remove("on");
      i = k;
      frames[i].classList.add("on");
      const t = new Date(Number(frames[i].dataset.time) * 1000);
      label.textContent = t.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });
    };
    const btn = h("button", { type: "button", class: "radar-play" }, "▶ Animar 2 h");
    btn.addEventListener("click", async () => {
      if (radarTimer) {
        stopRadar();
        show(frames.length - 1);
        btn.textContent = "▶ Animar 2 h";
        return;
      }
      const waiting = [...cards.radar.querySelectorAll("img[data-src]")];
      if (waiting.length) {
        btn.disabled = true;
        btn.textContent = "Carregando…";
        const loaded = waiting.map((img) => new Promise((done) => (img.onload = img.onerror = done)));
        for (const img of waiting) {
          img.src = img.dataset.src;
          img.removeAttribute("data-src");
        }
        // Com internet lenta, começa com o que já chegou.
        await Promise.race([Promise.all(loaded), new Promise((done) => setTimeout(done, 12000))]);
        if (!btn.isConnected) return; // o mapa foi redesenhado enquanto carregava
        btn.disabled = false;
      }
      btn.textContent = "■ Parar";
      show(0);
      radarTimer = setInterval(() => show((i + 1) % frames.length), 600);
    });
    cards.radar.append(btn);
  }

  data.weather = await invoke("get_weather");
  data.river = await invoke("get_river");
  data.radar = await invoke("get_radar");
  renderDash();

  renderAlerts(alerts, await invoke("get_alerts"));
  await listen("alerts-updated", (e) => renderAlerts(alerts, e.payload));

  await listen("radar-updated", (e) => {
    data.radar = e.payload;
    renderDash();
  });

  await listen("weather-updated", (e) => {
    data.weather = e.payload;
    renderDash();
  });
  await listen("river-updated", (e) => {
    data.river = e.payload;
    renderDash();
  });
  await listen("config-updated", async () => {
    const before = data.config.location;
    data.config = await invoke("get_config");
    renderDash();
    if (panels.config.hidden) settingsStale = true;
    const moved = before.lat !== data.config.location.lat || before.lon !== data.config.location.lon;
    if (moved) {
      if (panels.estacao.hidden) stationStale = true;
      else station.load();
    }
  });

  // ---------- Configurações ----------
  await buildSettings(panels.config);

  showTab(window.__APPCLIMA_TAB);
  await listen("open-tab", (e) => showTab(e.payload));
}
