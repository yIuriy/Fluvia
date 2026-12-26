// Aba "Configurações" da janela principal.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { h } from "./dom.js";
import { credits } from "./credits.js";

const THEMES = [
  ["padrao", "Pampa escuro (padrão)"],
  ["claro", "Pampa claro"],
  ["classico", "Clássico (v0.1)"],
];
const KIND_NAMES = {
  temperature: "Temperatura agora",
  forecast: "Previsão",
  river: "Nível do rio",
  station: "Estação meteorológica",
  radar: "Radar",
  alerts: "Alertas",
  "map:ir": "Mapa: infravermelho",
  "map:clouds": "Mapa: nuvens",
  "map:temp": "Mapa: temperatura do solo",
  "map:soil": "Mapa: umidade do solo",
};

/** Android 13+: pede a permissão de notificar. Devolve se está liberada. */
export async function allowNotifications() {
  if (await invoke("plugin:notification|is_permission_granted")) return true;
  return (await invoke("plugin:notification|request_permission")) === "granted";
}

const numOrNull = (s) => (s.trim() === "" || Number.isNaN(Number(s)) ? null : Number(s));

/** Monta o formulário de configurações dentro de `root`. */
export async function buildSettings(root) {
  root.classList.add("settings");
  const mobile = document.documentElement.classList.contains("mobile");
  const draft = await invoke("get_config");

  // ---------- Local ----------
  const locCurrent = h("p", { class: "current" });
  const showLocation = () => {
    const { name, lat, lon } = draft.location;
    locCurrent.textContent = `${name} (${lat.toFixed(2)}, ${lon.toFixed(2)})`;
  };
  const query = h("input", { type: "search", placeholder: "Nome da cidade" });
  const placeResults = h("ul", { class: "results" });
  const autoLocation = h("input", {
    type: "checkbox",
    checked: draft.auto_location,
    onchange: (e) => (draft.auto_location = e.target.checked),
  });
  const detectBtn = h("button", { type: "button" }, "Detectar agora");
  detectBtn.addEventListener("click", async () => {
    detectBtn.disabled = true;
    placeResults.replaceChildren(h("li", { class: "muted" }, "Detectando…"));
    try {
      draft.location = await invoke("detect_location");
      showLocation();
      placeResults.replaceChildren();
      stationResults.replaceChildren();
    } catch (e) {
      placeResults.replaceChildren(h("li", { class: "error" }, String(e)));
    } finally {
      detectBtn.disabled = false;
    }
  });

  async function searchPlaces() {
    const q = query.value.trim();
    if (!q) return;
    placeResults.replaceChildren(h("li", { class: "muted" }, "Buscando…"));
    try {
      const list = await invoke("search_places", { query: q });
      placeResults.replaceChildren(
        ...(list.length
          ? list.map((p) =>
              h(
                "li",
                {},
                h(
                  "button",
                  {
                    type: "button",
                    onclick: () => {
                      draft.location = { name: p.name, lat: p.latitude, lon: p.longitude };
                      // Escolher à mão desliga a detecção automática.
                      draft.auto_location = autoLocation.checked = false;
                      showLocation();
                      placeResults.replaceChildren();
                      stationResults.replaceChildren();
                    },
                  },
                  p.name,
                  h("span", { class: "muted" }, [p.admin1, p.country].filter(Boolean).join(", ")),
                ),
              ),
            )
          : [h("li", { class: "muted" }, "Nada encontrado.")]),
      );
    } catch (e) {
      placeResults.replaceChildren(h("li", { class: "error" }, String(e)));
    }
  }
  query.addEventListener("keydown", (e) => e.key === "Enter" && searchPlaces());

  // ---------- Rio ----------
  const riverCurrent = h("p", { class: "current" });
  const stationResults = h("ul", { class: "results" });
  const alertInput = h("input", { type: "number", min: "0", step: "1", placeholder: "ex.: 300" });
  const floodInput = h("input", { type: "number", min: "0", step: "1", placeholder: "ex.: 360" });
  const removeBtn = h("button", { type: "button", class: "link" }, "Remover estação");
  const autoStation = h("input", {
    type: "checkbox",
    checked: draft.auto_station,
    onchange: (e) => (draft.auto_station = e.target.checked),
  });

  const showRiver = () => {
    const r = draft.river;
    riverCurrent.textContent = r
      ? `${r.name} · ${r.river || "rio não informado"} · código ${r.code}`
      : "Nenhuma estação escolhida.";
    alertInput.value = r?.alert_cm ?? "";
    floodInput.value = r?.flood_cm ?? "";
    alertInput.disabled = floodInput.disabled = removeBtn.disabled = !r;
  };
  alertInput.addEventListener("input", () => draft.river && (draft.river.alert_cm = numOrNull(alertInput.value)));
  floodInput.addEventListener("input", () => draft.river && (draft.river.flood_cm = numOrNull(floodInput.value)));
  removeBtn.addEventListener("click", () => {
    draft.river = null;
    draft.auto_station = autoStation.checked = false;
    showRiver();
  });

  function selectStation(s) {
    // Cotas são de cada estação: trocar de estação zera os valores.
    draft.river = { code: s.code, name: s.name, river: s.river, alert_cm: null, flood_cm: null };
    // Escolher à mão desliga a escolha automática.
    draft.auto_station = autoStation.checked = false;
    const widget = draft.widgets.find((w) => w.kind === "river");
    if (widget) widget.enabled = true;
    stationResults.replaceChildren();
    showRiver();
    renderWidgets();
  }

  async function findStations() {
    stationResults.replaceChildren(
      h("li", { class: "muted" }, "Buscando… Na primeira vez a lista da ANA (~4 MB) é baixada e fica em cache."),
    );
    try {
      const list = await invoke("nearby_stations", { lat: draft.location.lat, lon: draft.location.lon });
      stationResults.replaceChildren(
        ...list.map((s) =>
          h(
            "li",
            {},
            h(
              "button",
              { type: "button", onclick: () => selectStation(s) },
              s.name,
              h("span", { class: "muted" }, `${s.river || "rio não informado"} · ${s.city} · ${s.distance_km.toFixed(0)} km`),
            ),
          ),
        ),
      );
    } catch (e) {
      stationResults.replaceChildren(h("li", { class: "error" }, String(e)));
    }
  }

  // ---------- Widgets ----------
  const widgetList = h("div", { class: "widgets" });
  function renderWidgets() {
    widgetList.replaceChildren(
      ...draft.widgets.map((w) =>
        h(
          "div",
          { class: "widget-row" },
          h("strong", {}, KIND_NAMES[w.layer ? `${w.kind}:${w.layer}` : w.kind] ?? w.id),
          h(
            "label",
            {},
            h("input", { type: "checkbox", checked: w.enabled, onchange: (e) => (w.enabled = e.target.checked) }),
            "Ativo",
          ),
          h(
            "label",
            {},
            h("input", {
              type: "checkbox",
              checked: w.always_on_top,
              onchange: (e) => (w.always_on_top = e.target.checked),
            }),
            "Sempre por cima",
          ),
          w.kind === "forecast" &&
            h(
              "label",
              {},
              "Dias",
              h("input", {
                type: "number",
                min: "1",
                max: "7",
                class: "short",
                value: w.days ?? 5,
                oninput: (e) => (w.days = Math.min(7, Math.max(1, Number(e.target.value) || 5))),
              }),
            ),
        ),
      ),
    );
  }

  // ---------- Geral ----------
  const themeSelect = h(
    "select",
    { onchange: (e) => (draft.theme = e.target.value) },
    THEMES.map(([id, name]) => h("option", { value: id }, name)),
  );
  themeSelect.value = draft.theme;

  // ---------- Widget da tela inicial (só no celular) ----------
  // O widget nativo lê widget_opacity do config.json; a mudança aparece ao sair do app.
  if (draft.widget_opacity == null) draft.widget_opacity = 55;
  const opacityValue = h("strong", {});
  const opacityPreview = h(
    "div",
    { class: "widget-preview" },
    h("span", { class: "wp-temp" }, "22°"),
    h("span", {}, "Céu limpo"),
    h("span", { class: "wp-river" }, "1,10 m · → estável"),
  );
  const paintOpacity = () => {
    opacityValue.textContent = `${draft.widget_opacity}%`;
    opacityPreview.style.setProperty("--op", String(draft.widget_opacity / 100));
  };
  const opacityInput = h("input", {
    type: "range",
    min: "0",
    max: "100",
    step: "5",
    value: draft.widget_opacity,
    oninput: (e) => {
      draft.widget_opacity = Number(e.target.value);
      paintOpacity();
    },
  });
  paintOpacity();

  // ---------- Rodapé ----------
  const status = h("span", { class: "status" });
  const notifySelect = h(
    "select",
    { onchange: (e) => (draft.alerts_notify_level = Number(e.target.value)) },
    [
      [1, "Atenção (todos)"],
      [2, "Perigo"],
      [3, "Grande perigo"],
      [0, "Não notificar"],
    ].map(([v, name]) => h("option", { value: String(v), selected: v === draft.alerts_notify_level }, name)),
  );

  // Avisos do rio: subida em 6 h (vazio = desligado) e, no celular, o nível sempre à vista.
  const riseInput = h("input", {
    type: "number", min: 5, max: 500, step: 5, placeholder: "—", "aria-label": "Subida em 6 h, em cm (vazio = não avisar)", value: draft.river_rise_cm ?? "",
    oninput: (e) => (draft.river_rise_cm = numOrNull(e.target.value)),
  });
  const testStatus = h("p", { class: "muted small" });
  const testBtn = h("button", { type: "button" }, "Testar notificação");
  testBtn.addEventListener("click", async () => {
    try {
      if (!(await allowNotifications())) {
        testStatus.textContent = "Notificações bloqueadas. Libere em Configurações do Android › Apps › Fluvia › Notificações.";
        return;
      }
      await invoke("test_notification");
      testStatus.textContent = mobile ? "Saia do app: o aviso deve chegar em até um minuto." : "Enviada.";
    } catch (e) {
      testStatus.textContent = String(e);
    }
  });
  const checkedAt = h("p", { class: "muted small" });
  if (mobile) {
    invoke("last_background_check").then((t) => {
      checkedAt.textContent = t
        ? `Última verificação com o app fora da tela: ${new Date(t).toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" })}.`
        : "Ainda não houve verificação com o app fora da tela.";
    });
  }

  async function save() {
    status.textContent = "Salvando…";
    try {
      await invoke("save_settings", { config: draft });
      status.textContent = "Salvo ✓";
      if (mobile && (draft.alerts_enabled || draft.river_rise_cm || draft.river_status)) await allowNotifications();
    } catch (e) {
      status.textContent = String(e);
    }
  }

  // replaceChildren é do DOM: tira os itens desligados (false) antes, senão viram texto.
  const parts = (...items) => items.filter(Boolean);
  // Duas colunas em janela larga (settings.css); numa estreita, uma embaixo da outra.
  root.replaceChildren(...parts(
    h("div", { class: "settings-col" },
    h(
      "section",
      {},
      h("h2", {}, "Local"),
      locCurrent,
      h("div", { class: "inline" }, h("label", { class: "check" }, autoLocation, "Detectar automaticamente"), detectBtn),
      h(
        "p",
        { class: "muted small" },
        mobile
          ? "Usa o GPS do celular (o Android pede permissão na primeira vez). Sem permissão, usa a cidade aproximada pela internet. Atualiza ao abrir e a cada 6 h."
          : "Usa a localização do Windows (Configurações › Privacidade › Localização). Se estiver desligada, usa a cidade aproximada pelo IP. Atualiza ao iniciar e a cada 6 h.",
      ),
      h("div", { class: "inline" }, query, h("button", { type: "button", onclick: searchPlaces }, "Buscar")),
      placeResults,
    ),
    h(
      "section",
      {},
      h("h2", {}, "Rio (telemetria da ANA)"),
      riverCurrent,
      h(
        "label",
        {},
        autoStation,
        "Usar a estação mais próxima que esteja mandando dados (até 100 km)",
      ),
      h(
        "div",
        { class: "inline" },
        h("button", { type: "button", onclick: findStations }, "Buscar estações perto do local"),
        removeBtn,
      ),
      stationResults,
      h(
        "div",
        { class: "inline" },
        h("label", {}, "Cota de alerta (cm)", alertInput),
        h("label", {}, "Cota de inundação (cm)", floodInput),
      ),
      h(
        "p",
        { class: "muted small" },
        "As cotas de cada estação são divulgadas pelo SGB (sistema SACE) e pela Defesa Civil. Deixe em branco se não souber.",
      ),
    ),
    h(
      "section",
      {},
      h("h2", {}, "Alertas"),
      h(
        "label",
        {},
        h("input", { type: "checkbox", checked: draft.alerts_enabled, onchange: (e) => (draft.alerts_enabled = e.target.checked) }),
        "Mostrar alertas para o município (INMET e CEMADEN)",
      ),
      h(
        "label",
        {},
        h("input", {
          type: "checkbox",
          checked: draft.alerts_civil_defense,
          onchange: (e) => (draft.alerts_civil_defense = e.target.checked),
        }),
        mobile
          ? "Incluir os alertas da Defesa Civil (~20 MB por consulta: a cada 3 h e só no Wi-Fi)"
          : "Incluir os alertas da Defesa Civil (~20 MB de internet por consulta; pausa em conexão limitada)",
      ),
      h("label", { class: "field" }, "Notificar a partir de", notifySelect),
      h("label", { class: "field" }, "Avisar se o rio subir em 6 h (cm; vazio = não)", riseInput),
      mobile &&
        h(
          "label",
          {},
          h("input", { type: "checkbox", checked: draft.river_status, onchange: (e) => (draft.river_status = e.target.checked) }),
          "Deixar o nível do rio fixo nas notificações, sem som",
        ),
      h("div", { class: "inline" }, testBtn),
      testStatus,
      mobile && checkedAt,
      h(
        "p",
        { class: "muted small" },
        mobile
          ? "O Fluvia verifica a cada 30 min, mesmo fechado, mas o Android pode atrasar horas com o celular parado. Com a economia de energia ligada, ele nem verifica, a não ser que a bateria do Fluvia esteja como “Sem restrições” nas configurações do Android."
          : "As notificações só chegam com o Fluvia aberto ou na bandeja. Para não perder nenhuma, ligue “Iniciar com o Windows” em Geral.",
        " As cotas do rio, se preenchidas, também geram alerta. Isto não substitui os avisos oficiais: envie seu CEP por SMS para 40199 e receba os da Defesa Civil.",
      ),
    ),
    ),
    h("div", { class: "settings-col" },
    // Widgets de área de trabalho, tema deles, iniciar com o Windows e "Fechar" só existem no PC.
    !mobile && h("section", {}, h("h2", {}, "Widgets"), widgetList),
    mobile &&
      h(
        "section",
        {},
        h("h2", {}, "Widget da tela inicial"),
        h("label", { class: "field" }, "Opacidade do fundo", opacityValue),
        opacityInput,
        h("div", { class: "widget-preview-wall" }, opacityPreview),
        h(
          "p",
          { class: "muted small" },
          "0% deixa o widget sem fundo (os textos têm sombra para continuar legíveis). O Android não permite desfocar o papel de parede. A mudança aparece no widget ao salvar e sair do app.",
        ),
      ),
    h(
      "section",
      {},
      h("h2", {}, "Geral"),
      !mobile && h("label", { class: "field" }, "Tema dos widgets", themeSelect),
      h(
        "label",
        { class: "field" },
        "Atualizar a cada (min)",
        h("input", {
          type: "number",
          min: "5",
          class: "short",
          value: draft.refresh_minutes,
          oninput: (e) => (draft.refresh_minutes = Math.max(5, Number(e.target.value) || 30)),
        }),
      ),
      !mobile &&
        h(
          "label",
          {},
          h("input", { type: "checkbox", checked: draft.autostart, onchange: (e) => (draft.autostart = e.target.checked) }),
          "Iniciar com o Windows",
        ),
    ),
    ),
    credits(),
    h(
      "footer",
      {},
      status,
      !mobile && h("button", { type: "button", onclick: () => getCurrentWindow().close() }, "Fechar"),
      h("button", { type: "button", class: "primary", onclick: save }, "Salvar"),
    ),
  ));

  showLocation();
  showRiver();
  renderWidgets();
}
