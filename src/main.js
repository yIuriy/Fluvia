import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./widget-frame.css";
// Fontes da identidade Pampa, empacotadas no app (funcionam offline, sem Google Fonts).
import "@fontsource-variable/inter";
import "@fontsource-variable/bricolage-grotesque";

const MAP_TITLES = { radar: "Radar", ir: "Infravermelho", clouds: "Nuvens", temp: "Temperatura do solo", soil: "Umidade do solo" };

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
  const data = { config: null, weather: null, river: null, radar: null, station: null, alerts: null };
  let maps = null;
  let drawAlerts = null;
  document.body.classList.add("widget-window");
  // Passar o mouse no mini-gráfico mostra hora e valor exatos.
  enableChartHover(document.body);

  async function applyConfig() {
    data.config = await invoke("get_config");
    document.getElementById("theme").href = `/themes/${data.config.theme}.css`;
    document.getElementById("custom-css").textContent = await invoke("get_custom_css");
    const widget = data.config.widgets.find((w) => w.id === widgetId);
    const layer = widget?.kind === "radar" ? "radar" : widget?.kind === "map" && widget.layer;
    if (!maps && MAP_TITLES[layer]) {
      const { createMaps } = await import("./maps.js");
      root.className = "widget widget-map";
      maps = createMaps(root, data, { layer, title: MAP_TITLES[layer], view: widget.view ?? [1.2, 0.85], style: widget.map_style });
      // O satélite publica a cada 10 min; o Rust guarda a resposta e os widgets a dividem.
      setInterval(maps.update, 10 * 60000);
    }
    if (widget?.kind === "alerts" && !drawAlerts) {
      drawAlerts = (await import("./alerts.js")).renderAlertsWidget;
      setInterval(render, 60000); // alerta vencido sai sozinho
    }
    render();
  }

  function render() {
    if (!data.config) return;
    draw();
    fit();
  }

  function draw() {
    if (maps) return maps.update();
    const widget = data.config.widgets.find((w) => w.id === widgetId);
    if (drawAlerts) {
      root.className = "widget widget-alerts";
      return drawAlerts(root, data.alerts);
    }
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
    if (e.button === 0 && e.detail === 1 && !e.target.closest("button")) win.startDragging();
  });
  // Clique direito abre o app no painel.
  document.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    invoke("show_main", { tab: "painel" });
  });

  // A altura da janela acompanha o conteúdo: sem espaço vazio e sem linha cortada.
  // O usuário escolhe só a largura (arrastando a borda lateral).
  // Com o widget coberto por outra janela o ResizeObserver fica parado: render() também chama.
  let fitTimer = 0;
  function fit() {
    clearTimeout(fitTimer);
    fitTimer = setTimeout(() => {
      const h = Math.ceil(root.getBoundingClientRect().height);
      if (h > 0 && Math.abs(h - innerHeight) > 2) invoke("fit_widget", { id: widgetId, height: h });
    }, 120);
  }
  new ResizeObserver(fit).observe(root);

  await applyConfig();
  data.weather = await invoke("get_weather");
  data.river = await invoke("get_river");
  data.radar = await invoke("get_radar");
  data.station = await invoke("get_station");
  data.alerts = await invoke("get_alerts");
  render();

  await listen("station-updated", (e) => {
    data.station = e.payload;
    render();
  });

  await listen("alerts-updated", (e) => {
    data.alerts = e.payload;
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
