// Janela principal: abas "Painel" (as informações dos widgets, maiores), "Estação"
// (observações e gráficos) e "Configurações".
// Só existe enquanto está aberta: fechar destrói a janela e libera a memória.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { renderers, riverChart } from "./widgets.js";
import { allowNotifications, buildSettings } from "./settings.js";
import { h } from "./dom.js";
import { createStationTab } from "./station.js";
import { enableChartHover } from "./chart.js";
import { renderAlerts } from "./alerts.js";
import { createMaps } from "./maps.js";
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
  async function showTab(id) {
    if (!panels[id]) id = "painel";
    if (id === "estacao" && stationStale) {
      stationStale = false;
      station.load();
    }
    for (const [key, panel] of Object.entries(panels)) {
      panel.hidden = key !== id;
      tabButtons[key].setAttribute("aria-selected", String(key === id));
    }
    if (id === "config" && settingsStale) {
      settingsStale = false;
      await buildSettings(panels.config);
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

  const maps = createMaps(cards.radar, data);
  function renderDash() {
    cards.overview.innerHTML = renderers.overview(data);
    cards.river.innerHTML = renderers.river({ ...data, widget: { full_chart: true } });
    addRiverControls();
    watchRiverChart();
    drawRiverChart();
    maps.update();
    updated.textContent = `Atualizado às ${new Date().toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })}`;
  }

  // ---------- Gráfico e mapa no tamanho do cartão ----------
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
      maps.resize();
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

  data.weather = await invoke("get_weather");
  data.river = await invoke("get_river");
  data.radar = await invoke("get_radar");
  renderDash();

  renderAlerts(alerts, await invoke("get_alerts"));
  await listen("alerts-updated", (e) => renderAlerts(alerts, e.payload));
  if (document.documentElement.classList.contains("mobile")) offerNotifications(alerts);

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

/** Android: enquanto faltar a permissão, o Painel oferece ligar os avisos com o app fechado. */
async function offerNotifications(alerts) {
  const { alerts_enabled, alerts_notify_level, river_rise_cm } = await invoke("get_config");
  if (!(alerts_enabled && alerts_notify_level > 0) && !river_rise_cm) return;
  warnPowerSaving(alerts);
  if (await invoke("plugin:notification|is_permission_granted")) return;
  const btn = h("button", { type: "button", class: "enable-notices" }, "Ativar avisos com o app fechado");
  btn.addEventListener("click", async () => {
    if (await allowNotifications()) btn.remove();
    else btn.textContent = "Bloqueado: libere nas configurações do Android";
  });
  alerts.after(btn);
}

/** Android: a economia de energia corta a internet do app fechado, e os avisos deixam de chegar. */
function warnPowerSaving(alerts) {
  const power = window.FluviaPower;
  if (!power) return;
  const box = h(
    "section",
    { class: "power-warning", role: "status" },
    h("strong", {}, "Avisos parados com o app fechado"),
    h("p", {}, "A economia de energia do celular está bloqueando o Fluvia. Em Bateria, escolha “Sem restrições”."),
    h("button", { type: "button", class: "enable-notices", onclick: () => power.openSettings() }, "Abrir configurações do Fluvia"),
  );
  const check = () => (power.blocked() ? alerts.after(box) : box.remove());
  check();
  // Ao voltar das configurações do Android, confere de novo.
  document.addEventListener("visibilitychange", () => document.hidden || check());
}
