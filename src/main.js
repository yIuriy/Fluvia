import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./widget-frame.css";
// Fontes da identidade Pampa, empacotadas no app (funcionam offline, sem Google Fonts).
import "@fontsource-variable/inter";
import "@fontsource-variable/bricolage-grotesque";

const win = getCurrentWindow();

// Celular: só existe a janela principal; a classe "mobile" ajusta layout e esconde o que é do PC.
if (/Android|iPhone|iPad/i.test(navigator.userAgent)) document.documentElement.classList.add("mobile");

if (win.label === "main") {
  // A janela principal vem num arquivo separado, carregado só quando ela abre.
  const { startApp } = await import("./app.js");
  await startApp();
} else {
  await startWidget();
}

// Cada widget é uma janela com label "widget-<id>"; o id liga a janela ao config.json.
async function startWidget() {
  const { renderers } = await import("./widgets.js");
  const { enableChartHover } = await import("./chart.js");
  const widgetId = win.label.replace(/^widget-/, "");
  const root = document.getElementById("app");
  const data = { config: null, weather: null, river: null, radar: null, station: null };
  document.body.classList.add("widget-window");
  // Passar o mouse no mini-gráfico mostra hora e valor exatos.
  enableChartHover(document.body);

  async function applyConfig() {
    data.config = await invoke("get_config");
    document.getElementById("theme").href = `/themes/${data.config.theme}.css`;
    document.getElementById("custom-css").textContent = await invoke("get_custom_css");
    render();
  }

  function render() {
    if (!data.config) return;
    const widget = data.config.widgets.find((w) => w.id === widgetId);
    const renderer = widget && renderers[widget.kind];
    root.className = `widget widget-${widget?.kind ?? "desconhecido"}`;
    root.innerHTML = renderer
      ? renderer({ ...data, widget })
      : `<p class="muted">Widget "${widgetId}" sem tipo conhecido.</p>`;
  }

  // Botão × (aparece ao passar o mouse): remove o widget. Religa em Configurações › Widgets.
  const close = document.createElement("button");
  close.className = "widget-close";
  close.type = "button";
  close.textContent = "×";
  close.title = "Remover widget (religue em Configurações › Widgets)";
  close.addEventListener("click", () => invoke("disable_widget", { id: widgetId }));
  document.body.append(close);

  // Arrastar o widget clicando em qualquer ponto dele (menos no ×).
  document.addEventListener("mousedown", (e) => {
    // Só o primeiro clique arrasta: num duplo clique o Windows maximizaria a janela.
    if (e.button === 0 && e.detail === 1 && !e.target.closest(".widget-close")) win.startDragging();
  });
  // Clique direito abre o app no painel.
  document.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    invoke("show_main", { tab: "painel" });
  });

  // A altura da janela acompanha o conteúdo: sem espaço vazio e sem linha cortada.
  // O usuário escolhe só a largura (arrastando a borda lateral).
  let fitTimer = 0;
  new ResizeObserver(() => {
    clearTimeout(fitTimer);
    fitTimer = setTimeout(() => {
      const h = Math.ceil(root.getBoundingClientRect().height);
      if (h > 0 && Math.abs(h - innerHeight) > 2) invoke("fit_widget", { id: widgetId, height: h });
    }, 120);
  }).observe(root);

  await applyConfig();
  data.weather = await invoke("get_weather");
  data.river = await invoke("get_river");
  data.radar = await invoke("get_radar");
  data.station = await invoke("get_station");
  render();

  await listen("station-updated", (e) => {
    data.station = e.payload;
    render();
  });

  await listen("radar-updated", (e) => {
    data.radar = e.payload;
    render();
  });

  await listen("weather-updated", (e) => {
    data.weather = e.payload;
    render();
  });
  await listen("river-updated", (e) => {
    data.river = e.payload;
    render();
  });
  await listen("config-updated", applyConfig);
}
