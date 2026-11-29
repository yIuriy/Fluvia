// Janela principal: abas "Painel" (as informações dos widgets, maiores), "Estação"
// (observações e gráficos) e "Configurações".
// Só existe enquanto está aberta: fechar destrói a janela e libera a memória.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { renderers } from "./widgets.js";
import { buildSettings, h } from "./settings.js";
import { createStationTab } from "./station.js";
import { enableChartHover } from "./chart.js";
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
    temperature: h("div", { class: "card widget-temperature" }),
    river: h("div", { class: "card widget-river" }),
    radar: h("div", { class: "card widget-radar" }),
    forecast: h("div", { class: "card widget-forecast" }),
  };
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
    h("div", { class: "dash-grid" }, Object.values(cards)),
    h("div", { class: "dash-footer" }, updated, refreshBtn),
  );

  const dark = matchMedia("(prefers-color-scheme: dark)");
  function renderDash() {
    stopRadar();
    // No painel: previsão da semana inteira e radar mais largo, com todos os quadros para animar.
    const widget = {
      days: 7,
      view: [2, 0.9],
      all_frames: true,
      full_chart: true,
      map_style: dark.matches ? "Dark" : "Light",
    };
    for (const [kind, card] of Object.entries(cards)) {
      card.innerHTML = renderers[kind]({ ...data, widget });
    }
    addRadarControls();
    addRiverControls();
    updated.textContent = `Atualizado às ${new Date().toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })}`;
  }

  // ---------- Período do gráfico do rio (vale também para o widget) ----------
  function addRiverControls() {
    if (!data.config.river) return;
    const current = data.config.river_hours ?? 48;
    const buttons = RIVER_PERIODS.map(([hours, label]) => {
      const btn = h("button", { type: "button", "aria-pressed": String(hours === current) }, label);
      btn.addEventListener("click", async () => {
        if (hours === current) return;
        for (const b of buttons) b.disabled = true;
        btn.textContent = "Carregando…";
        try {
          await invoke("set_river_hours", { hours });
        } catch (e) {
          btn.textContent = label;
          for (const b of buttons) b.disabled = false;
          console.error(e);
        }
      });
      return btn;
    });
    // Insere logo abaixo do cabeçalho do card.
    cards.river.querySelector("header")?.after(h("div", { class: "periods" }, buttons));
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
    const btn = h("button", { type: "button", class: "radar-play" }, "▶ Animar últimas 2 h");
    btn.addEventListener("click", () => {
      if (radarTimer) {
        stopRadar();
        show(frames.length - 1);
        btn.textContent = "▶ Animar últimas 2 h";
        return;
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
