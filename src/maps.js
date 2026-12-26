// Mapas do Painel e dos widgets: radar, imagens de satélite e temperatura.
// Só o mapa aberto é buscado; os outros esperam o clique. "Expandir" ocupa a janela toda,
// e o mouse mostra o valor do ponto: na temperatura ele vem da malha de dados; nas imagens, da cor
// do pixel, desfeita pela escala oficial.
import { invoke } from "@tauri-apps/api/core";
import { h } from "./dom.js";
import {
  MAP_ZOOM, project, unproject, tileList, mapScale, interpolate, colorAt, valueAt, infraredAt, rainText,
  whereabouts, gradient, imageAge, olderImage, TEMP_COLORS, IR_COLORS, SOIL_COLORS, RADAR_COLORS,
} from "./map-math.js";
import "./radar.css";
import "./maps.css";

const ESRI = "https://server.arcgisonline.com/ArcGIS/rest/services";
const LAYERS = {
  radar: {
    name: "Radar",
    hint: "Chuva vista pelo radar",
    source: "O radar",
    credit: "Radar RainViewer",
    legend: { stops: RADAR_COLORS, min: 10, max: 60, ticks: [], ends: ["chuva fraca", "forte"] },
  },
  ir: {
    name: "Infravermelho",
    hint: "Temperatura do topo das nuvens: quanto mais fria, mais alta a nuvem",
    source: "A NASA",
    credit: "NASA GIBS · GOES-East",
    legend: { stops: IR_COLORS, min: -80, max: 40, ticks: [-80, -60, -40, -20, 0, 20, 40], unit: "°C", ends: ["tempestade alta", "sem nuvem"] },
  },
  clouds: {
    name: "Nuvens",
    hint: "Nuvens em cor real; à noite, imagem composta com as luzes das cidades",
    source: "A NASA",
    credit: "NASA GIBS · GOES-East",
  },
  temp: {
    name: "Temperatura",
    hint: "Temperatura prevista pelo modelo, não medida",
    credit: "Open-Meteo (modelo)",
    legend: { stops: TEMP_COLORS, min: 0, max: 45, ticks: [0, 10, 20, 30, 40], unit: "°C" },
  },
  soil: {
    name: "Umidade do solo",
    hint: "Quanto da camada de cima do solo (5 cm) é água",
    source: "A NASA",
    credit: "NASA GIBS · SMAP",
    legend: { stops: SOIL_COLORS, min: 0, max: 0.6, ticks: [0, 0.2, 0.4, 0.6], unit: "%", ends: ["seco", "encharcado"] },
  },
};
/** Maior lado do mapa, em tiles: segura o número de imagens e de pontos num monitor muito largo. */
const MAX_VIEW = 5;
const SLOW_MS = 40000;
/** A NASA anuncia o horário novo antes de publicar a imagem toda: quantas vezes voltar 10 min. */
const MAX_BACK = 3;

const clock = (unix) =>
  new Date(unix * 1000).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });

/**
 * `data` é o objeto do Painel (usa `config.location` e `radar`).
 * `fixed`, nos widgets: { layer, title, view, style } mostra um mapa só, sem botões, com
 * view = [largura, altura] em tiles do zoom 7 (1 tile ≈ 270 km no RS) e style "Dark" ou "Light".
 */
export function createMaps(card, data, fixed) {
  let layer = fixed?.layer ?? "radar";
  const infos = {}; // resposta do último pedido de cada mapa
  const older = {}; // imagem anterior em uso, porque a anunciada veio incompleta: { from, info, back }
  let scene = null; // o que está na tela: { key, layer, place, map, layers, main, ... }
  let next = null; // cena nova do mesmo mapa, esperando as imagens para trocar
  let size = [366, 262];
  let view = [1.2, 0.85];
  let loadId = 0;
  let loading = null;
  let settleId = 0;
  let timer = null; // animação do radar
  let kind = "soil";
  let hour = 0; // hora escolhida na temperatura (unix); fora da lista = agora
  let mouse = null; // posição do mouse ou do dedo sobre o mapa

  const scheme = matchMedia("(prefers-color-scheme: dark)");
  const isDark = () => (fixed ? fixed.style !== "Light" : scheme.matches);
  const stage = h("div", { class: "map-stage" });
  const time = h("span", { class: "map-time", "aria-live": "polite" });
  const note = h("div", { class: "map-note", role: "status", hidden: true });
  const tip = h("div", { class: "map-tip", hidden: true });
  const dot = h("div", { class: "map-dot", hidden: true }); // ponto tocado (o dedo não deixa cursor)
  const controls = h("div", { class: "map-controls" });
  const legend = h("div", { class: "map-legend" });
  const scale = h("span", { class: "radar-scale" });
  const credit = h("span", { class: "radar-credit" });
  const grow = h("button", { type: "button", class: "map-btn", "aria-expanded": "false", onclick: () => expand() });
  const tabs = Object.entries(LAYERS).map(([id, l]) =>
    h("button", { type: "button", title: l.hint, "data-map": id, onclick: () => select(id) }, l.name));
  // No cartão estreito, esta lista toma o lugar dos botões (o CSS escolhe).
  const list = h("select", { class: "map-list", "aria-label": "Mapa", onchange: () => select(list.value) },
    Object.entries(LAYERS).map(([id, l]) => h("option", { value: id }, l.name)));
  card.replaceChildren(
    fixed ? h("header", { class: "map-head" }, h("span", { class: "place" }, fixed.title), time) : h("header", { class: "map-head" }, list, h("div", { class: "periods", role: "group", "aria-label": "Mapa" }, tabs),
      h("div", { class: "map-actions" }, time, grow)),
    stage,
    note,
    h("div", { class: "map-foot" }, h("div", { class: "map-left" }, legend, !fixed && controls), h("div", { class: "map-right" }, !fixed && scale, credit)),
    dot,
    tip,
  );
  markTabs();
  labelGrow(false);

  const place = () => `${data.config.location.lat},${data.config.location.lon}`;

  function markTabs() {
    for (const b of tabs) b.setAttribute("aria-pressed", String(b.dataset.map === layer));
    list.value = layer;
  }

  function labelGrow(on) {
    // Desenhado, não em texto: a seta "⤢" sai minúscula nas fontes do Android.
    grow.innerHTML = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="${on ? "M3 3l10 10M13 3L3 13" : "M9.5 2.5h4v4M13.5 2.5l-5 5M6.5 13.5h-4v-4M2.5 13.5l5-5"}"/></svg>`;
    grow.append(h("span", {}, on ? "Fechar" : "Expandir"));
    grow.setAttribute("aria-label", on ? "Fechar" : "Expandir");
    grow.setAttribute("aria-expanded", String(on));
  }

  function say(text, retry) {
    note.hidden = !text;
    note.replaceChildren(text ?? "", ...(retry ? [h("button", { type: "button", onclick: retry }, "Tentar de novo")] : []));
  }

  function select(id) {
    if (id === layer) return;
    stop();
    layer = id;
    scene = next = null;
    loading = null;
    markTabs();
    load();
  }

  /** Busca os dados do mapa aberto e desenha. O Rust guarda a resposta: repetir é barato. */
  async function load() {
    const id = layer;
    if (id === "radar") {
      if (data.radar) return draw();
      if (!scene) blank();
      return say("Carregando…");
    }
    measure();
    const area = id === "temp" ? meshArea() : null;
    const target = `${id}@${place()}@${area}`;
    if (loading === target) return;
    loading = target;
    const mine = ++loadId;
    const had = scene?.layer === id && scene.place === place();
    if (!had) {
      blank();
      say("Carregando…");
    }
    try {
      const info = area ? await invoke("get_temperature", { area }) : await invoke("get_map", { layer: id });
      if (mine !== loadId || id !== layer) return;
      infos[id] = older[id] && older[id].from === info.time ? older[id].info : info;
      draw();
    } catch (e) {
      // Com uma imagem já na tela, ela continua ali: a hora ao lado mostra a idade.
      if (mine === loadId && id === layer && (!had || area)) say(String(e), load);
    } finally {
      if (mine === loadId) loading = null;
    }
  }

  // ---------- Camadas ----------

  // A NASA proíbe o navegador de guardar as imagens; sem isto, trocar de mapa ou aumentar
  // a janela baixaria tudo de novo.
  const kept = new Map();
  function tile(url, keep, readable) {
    const old = kept.get(url);
    if (old) return old;
    const img = new Image();
    img.alt = "";
    img.draggable = false;
    if (readable) img.crossOrigin = "anonymous"; // para ler a cor do pixel
    const t = { img, state: "wait" };
    t.done = new Promise((done) => {
      img.onload = () => done((t.state = "ok"));
      img.onerror = () => {
        kept.delete(url);
        img.style.visibility = "hidden"; // sem o ícone de imagem quebrada
        done((t.state = "fail"));
      };
    });
    img.src = url;
    if (keep) {
      kept.set(url, t);
      if (kept.size > 80) kept.delete(kept.keys().next().value);
    }
    return t;
  }

  /** Camada de imagens. `sync` põe cada uma no lugar, pede as que faltam e tira as que saíram. */
  function tileLayer(zoom, url, { cls = "", keep = false, readable = false } = {}) {
    const el = h("div", { class: `tiles ${cls}` });
    const on = new Map();
    return {
      el,
      list: () => [...on.values()],
      sync() {
        const { lat, lon } = data.config.location;
        const want = new Map(tileList(lat, lon, zoom, view).map((t) => [url(t), t]));
        for (const [u, t] of on) {
          if (want.has(u)) continue;
          t.img.remove();
          on.delete(u);
        }
        for (const [u, { style }] of want) {
          let t = on.get(u);
          if (!t) {
            t = tile(u, keep, readable);
            on.set(u, t);
            el.append(t.img);
          }
          t.img.style.cssText = style;
        }
      },
      /** Imagem sob o ponto (x, y do mapa) e a posição dentro dela, de 0 a 1. */
      at(x, y) {
        const n = 2 ** zoom;
        const [tx, ty] = [x, y].map((v) => v * 2 ** (zoom - MAP_ZOOM));
        const t = on.get(url({ z: zoom, x: ((Math.floor(tx) % n) + n) % n, y: Math.floor(ty) }));
        return t && { ...t, u: tx - Math.floor(tx), v: ty - Math.floor(ty) };
      },
    };
  }

  // ---------- Desenho ----------

  function measure() {
    const { clientWidth: w, clientHeight: ht } = stage;
    if (w && ht) size = [w, ht]; // aba escondida: mantém o último tamanho
    if (fixed) {
      view = fixed.view;
      return size[0] / view[0];
    }
    // A área segue o cartão: numa tela grande aparece mais região, não um mapa esticado.
    const px = Math.max(256, Math.min(420, size[0] / 2), Math.max(...size) / MAX_VIEW);
    view = size.map((s) => s / px);
    return px;
  }

  /** Cena com o mapa de fundo e o pino; as camadas de cada mapa entram por cima. */
  function makeScene(key) {
    const map = h("div", { class: "radar-map" });
    const pin = h("div", { class: "map-pin" }, h("span", { class: "radar-pin", title: data.config.location.name }));
    const style = isDark() ? "Dark" : "Light";
    const base = tileLayer(MAP_ZOOM + 1, (t) => `${ESRI}/Canvas/World_${style}_Gray_Base/MapServer/tile/${t.z}/${t.y}/${t.x}`);
    map.append(base.el, pin);
    const made = { key, layer, place: place(), map, pin, layers: [base], main: null, frames: [], paint: null };
    made.add = (l, el = l.el) => {
      pin.before(el);
      made.layers.push(l);
      return l;
    };
    return made;
  }

  const borders = () =>
    tileLayer(MAP_ZOOM, (t) => `${ESRI}/Reference/World_Boundaries_and_Places/MapServer/tile/${t.z}/${t.y}/${t.x}`, { cls: "map-borders" });

  /** Põe tudo no lugar para o tamanho atual. */
  function layout() {
    for (const s of [scene, next]) {
      if (!s) continue;
      s.map.style.setProperty("--ratio", view[0] / view[1]);
      for (const l of s.layers) l.sync();
      s.paint?.();
    }
    const { bar, part } = mapScale(data.config.location.lat, view[0]);
    scale.style.setProperty("--ratio", view[0] / view[1]);
    scale.style.setProperty("--part", part);
    scale.dataset.km = `${bar} km`;
    showTip();
  }

  /** Só o mapa de fundo, enquanto os dados não chegam. */
  function blank() {
    settleId++;
    measure();
    next = null;
    scene = makeScene(null);
    scene.layer = null;
    stage.replaceChildren(scene.map);
    time.textContent = "";
    controls.replaceChildren();
    furniture();
    layout();
  }

  /** Legenda e créditos. */
  function furniture() {
    const l = LAYERS[layer];
    credit.textContent = `Mapa © Esri · ${l.credit}`;
    legend.hidden = !l.legend;
    if (!l.legend) return legend.replaceChildren();
    const { stops, min, max, ticks, unit, ends } = l.legend;
    const text = (v) => (unit === "%" ? Math.round(v * 100) : String(v).replace("-", "−"));
    const row = h("div", { class: "map-ticks" }, ticks.map((v, i) =>
      h("span", { class: v === max ? "map-end" : "", style: `left:${((v - min) / (max - min)) * 100}%` }, `${text(v)}${i === ticks.length - 1 ? ` ${unit}` : ""}`)));
    legend.replaceChildren(
      ...(ends ? [h("div", { class: "map-ends" }, ends.map((e) => h("span", {}, e)))] : []),
      h("div", { class: "map-bar", style: `background:${gradient(stops, min, max)}` }),
      ...(ticks.length ? [row] : []),
    );
  }

  function draw() {
    if (!scene) blank();
    const px = measure();
    const info = layer === "radar" ? data.radar : infos[layer];
    const stamp = layer === "radar" ? info.frames.at(-1).time : (info.time ?? info.times[0]);
    const theme = `${isDark()}`;
    const key = [layer, place(), theme, layer === "radar" && px > 256, stamp].join();
    if ((next ?? scene).key === key) {
      layout();
      updateTime();
      return settle();
    }
    // Imagem mais nova do mesmo mapa: a antiga fica na tela até a nova chegar.
    const hold = scene.layer === layer && scene.place === place() && scene.theme === theme && layer !== "temp";
    const made = makeScene(key);
    made.theme = theme;
    if (layer === "radar") radarScene(made, info, px);
    else if (layer === "temp") tempScene(made);
    else {
      const url = (t) => info.url.replace("{z}", t.z).replace("{y}", t.y).replace("{x}", t.x);
      made.main = made.add(tileLayer(info.zoom, url, { cls: `map-${layer}`, keep: true, readable: true }));
      made.add(borders());
    }
    next = made;
    if (!hold) swap();
    else layout();
    settle();
  }

  function swap() {
    if (!next) return;
    scene = next;
    next = null;
    stage.replaceChildren(scene.map);
    furniture();
    controls.replaceChildren(...(scene.controls ?? []));
    layout();
    updateTime();
  }

  function canGoBack() {
    const info = infos[layer];
    if (layer === "radar" || layer === "temp" || !info || !olderImage(info)) return false;
    return older[layer]?.info !== info || older[layer].back < MAX_BACK;
  }

  /** Espera as imagens do mapa e avisa o que faltou. */
  async function settle() {
    const mine = ++settleId;
    const list = (next ?? scene).main?.list() ?? [];
    if (list.some((t) => t.state === "wait")) {
      // Sem piscar o aviso quando a imagem chega logo.
      const late = setTimeout(() => mine === settleId && !next && say("Carregando…"), 400);
      let slow;
      await Promise.race([
        Promise.all(list.map((t) => t.done)),
        new Promise((r) => (slow = setTimeout(r, SLOW_MS))),
        // Faltou um pedaço e há imagem anterior: não espera o resto.
        new Promise((r) => canGoBack() && list.forEach((t) => t.done.then((s) => s === "fail" && r()))),
      ]);
      clearTimeout(late);
      clearTimeout(slow);
    }
    if (mine !== settleId) return;
    if (list.some((t) => t.state === "fail") && canGoBack()) {
      const { from, back } = older[layer] ?? {};
      const again = from && infos[layer] === older[layer].info;
      const info = olderImage(infos[layer]);
      older[layer] = { from: again ? from : infos[layer].time, info, back: again ? back + 1 : 1 };
      infos[layer] = info;
      return draw();
    }
    swap();
    showTip(); // o valor sob o mouse esperava a imagem
    const bad = list.filter((t) => t.state !== "ok");
    if (!bad.length) return say(null);
    const again = () => {
      for (const [url, t] of kept) if (t.state !== "ok") kept.delete(url);
      delete older[layer];
      scene = null;
      load();
    };
    const { source } = LAYERS[layer];
    say(bad.length === list.length ? `${source} não enviou as imagens.` : "Parte da imagem não carregou.", again);
  }

  function updateTime() {
    if (!scene?.layer) return;
    if (layer === "radar") {
      if (!timer) time.textContent = clock(data.radar.frames.at(-1).time);
    } else if (layer !== "temp" && infos[layer]) time.textContent = imageAge(infos[layer].time);
  }

  // ---------- Radar: animação das últimas 2 h ----------

  function stop() {
    clearInterval(timer);
    timer = null;
  }

  function radarScene(made, { host, frames: shots }, px) {
    const frame = (shot, before) => {
      const url = (t) => `${host}${shot.path}/${px > 256 ? 512 : 256}/${t.z}/${t.x}/${t.y}/2/1_1.png`;
      const l = tileLayer(MAP_ZOOM, url, { readable: true });
      const el = h("div", { class: `radar-frame${before ? "" : " on"}` }, l.el);
      if (before) {
        before.before(el);
        made.layers.push(l);
      } else made.add(l, el);
      return { el, layer: l, time: shot.time };
    };
    const last = frame(shots.at(-1));
    made.main = last.layer;
    if (shots.length < 2) return;
    const btn = h("button", { type: "button", class: "radar-play" }, "▶ Animar 2 h");
    made.controls = [btn];
    let frames = null;
    let i = 0;
    const show = (k) => {
      frames[i].el.classList.remove("on");
      i = k;
      frames[i].el.classList.add("on");
      made.main = frames[i].layer;
      time.textContent = clock(frames[i].time);
      showTip();
    };
    btn.addEventListener("click", async () => {
      if (timer) {
        stop();
        show(frames.length - 1);
        btn.textContent = "▶ Animar 2 h";
        return draw(); // pode ter chegado imagem nova durante a animação
      }
      if (!frames) {
        btn.disabled = true;
        btn.textContent = "Carregando…";
        const older = shots.slice(0, -1).map((s) => frame(s, last.el));
        for (const f of older) f.layer.sync();
        // Com internet lenta, começa com o que já chegou.
        await Promise.race([
          Promise.all(older.flatMap((f) => f.layer.list().map((t) => t.done))),
          new Promise((done) => setTimeout(done, 12000)),
        ]);
        if (scene !== made) return; // o mapa mudou enquanto carregava
        btn.disabled = false;
        frames = [...older, last];
        i = frames.length - 1;
      }
      btn.textContent = "■ Parar";
      show(0);
      timer = setInterval(() => show((i + 1) % frames.length), 600);
    });
  }

  // ---------- Temperatura: solo ou ar, agora até 24 h à frente ----------

  const MESH = 0.25; // distância entre os pontos, em tiles (STEP em maps.rs)

  /** Área da malha que cobre a tela, com um ponto de folga para a curva entre eles. */
  function meshArea() {
    const [x, y] = view.map((v) => Math.ceil(v / 2 / MESH) + 1);
    return [-x, -y, x, y];
  }

  /** Temperatura a (dx, dy) tiles do local, na hora escolhida; null fora do que já foi buscado. */
  function tempAt(dx, dy) {
    const info = infos.temp;
    const k = Math.max(0, info.times.indexOf(hour));
    return interpolate(info[kind][k], info.nx, info.ny, dx / MESH - info.x0, dy / MESH - info.y0);
  }

  function tempScene(made) {
    const canvas = h("canvas", { class: "map-heat" });
    made.pin.before(canvas);
    made.add(borders());
    const value = h("b", { class: "map-value" });
    made.pin.append(value);
    const kinds = [["soil", "Solo"], ["air", "Ar"]].map(([id, name]) =>
      h("button", { type: "button", onclick: () => ((kind = id), layout()) }, name));
    const slider = h("input", { type: "range", min: 0, max: infos.temp.times.length - 1, "aria-label": "Hora da previsão" });
    slider.value = Math.max(0, infos.temp.times.indexOf(hour));
    slider.addEventListener("input", () => {
      hour = Number(slider.value) ? infos.temp.times[slider.value] : 0;
      layout();
    });
    made.controls = [h("div", { class: "periods" }, kinds), slider];

    made.paint = () => {
      const { times } = infos.temp;
      kinds.forEach((b, i) => b.setAttribute("aria-pressed", String((i === 0) === (kind === "soil"))));
      // Poucos pixels bastam: o navegador suaviza ao esticar.
      const [w, ht] = [150, Math.max(1, Math.round((150 * view[1]) / view[0]))];
      if (canvas.width !== w || canvas.height !== ht) [canvas.width, canvas.height] = [w, ht];
      const ctx = canvas.getContext("2d");
      const img = ctx.createImageData(w, ht);
      let any = false;
      for (let y = 0; y < ht; y++) {
        for (let x = 0; x < w; x++) {
          const v = tempAt(((x + 0.5) / w - 0.5) * view[0], ((y + 0.5) / ht - 0.5) * view[1]);
          if (v == null) continue;
          any = true;
          img.data.set([...colorAt(TEMP_COLORS, v), 255], (y * w + x) * 4);
        }
      }
      ctx.putImageData(img, 0, 0);
      const here = tempAt(0, 0);
      value.textContent = here == null ? "" : `${Math.round(here)}°`;
      const k = Math.max(0, times.indexOf(hour));
      const day = new Date(times[k] * 1000).toDateString() === new Date().toDateString() ? "hoje" : "amanhã";
      const text = k ? `${day}, ${clock(times[k])}` : "agora";
      time.textContent = any || loading ? text : `${text} · sem dados`;
      slider.setAttribute("aria-valuetext", text);
    };
  }

  // ---------- Valor sob o mouse ----------

  const one = document.createElement("canvas");
  const reader = one.getContext("2d", { willReadFrequently: true });
  const whole = new WeakMap(); // imagem → pixels (só as da NASA, de 256 px)

  /** Cor do ponto (x, y do mapa): { color, pixels, px, py }; null enquanto a imagem não chegou. */
  function pixelAt(x, y) {
    const t = scene.main?.at(x, y);
    if (t?.state !== "ok") return null;
    const { naturalWidth: w, naturalHeight: ht } = t.img;
    const [px, py] = [Math.floor(t.u * w), Math.floor(t.v * ht)];
    if (layer === "radar") {
      // Um pixel por vez: são muitos quadros grandes para guardar.
      one.width = one.height = 1;
      reader.drawImage(t.img, px, py, 1, 1, 0, 0, 1, 1);
      return { color: reader.getImageData(0, 0, 1, 1).data };
    }
    let pixels = whole.get(t.img);
    if (!pixels) {
      [one.width, one.height] = [w, ht];
      reader.drawImage(t.img, 0, 0);
      whole.set(t.img, (pixels = reader.getImageData(0, 0, w, ht)));
    }
    return { color: pixels.data.subarray((py * w + px) * 4, (py * w + px) * 4 + 4), pixels, px, py };
  }

  const degrees = (v) => `${String(Math.round(v)).replace("-", "−")} °C`;

  /** Texto do valor a (dx, dy) tiles do local, que é o ponto (x, y) do mapa; null se ainda não chegou. */
  function valueText(dx, dy, x, y) {
    if (layer === "temp") {
      const v = tempAt(dx, dy);
      return v == null ? null : `${kind === "soil" ? "Solo" : "Ar"}: ${degrees(v)}`;
    }
    if (layer === "clouds") return ""; // é uma foto: não há valor para mostrar
    const p = pixelAt(x, y);
    if (!p) return null;
    if (layer === "ir") {
      const v = infraredAt(p.pixels, p.px, p.py);
      return v == null ? "Sem dado" : `Topo visto: ${degrees(v)}`;
    }
    if (layer === "soil") {
      return p.color[3] < 128 ? "Sem dado" : `${Math.round(valueAt(SOIL_COLORS, p.color) * 100)}% de água no solo`;
    }
    return rainText(p.color[3] < 8 ? null : valueAt(RADAR_COLORS, p.color));
  }

  function showTip() {
    tip.hidden = dot.hidden = true;
    if (!mouse || !scene?.layer) return;
    const box = scene.map.getBoundingClientRect();
    const dx = ((mouse.x - box.left) / box.width - 0.5) * view[0];
    const dy = ((mouse.y - box.top) / box.height - 0.5) * view[1];
    const here = data.config.location;
    const [x, y] = project(here.lat, here.lon).map((v, i) => v + [dx, dy][i]);
    let value;
    try {
      value = valueText(dx, dy, x, y);
    } catch (e) {
      console.error(e); // imagem que não pode ser lida: mostra só o lugar
      value = "";
    }
    tip.replaceChildren(
      ...(value === "" ? [] : [h("b", {}, value ?? "Carregando…")]),
      h("span", {}, whereabouts(here, unproject(x, y))),
    );
    tip.hidden = false;
    // Ao lado do mouse, sem sair do mapa.
    const area = stage.getBoundingClientRect();
    const [mx, my] = [mouse.x - area.left, mouse.y - area.top];
    const side = mx + 16 + tip.offsetWidth > area.width - 6 ? mx - tip.offsetWidth - 12 : mx + 16;
    // No toque, centrado acima do ponto: embaixo o dedo cobriria o valor.
    const left = mouse.touch ? Math.min(mx - tip.offsetWidth / 2, area.width - 6 - tip.offsetWidth) : side;
    const above = my - tip.offsetHeight - (mouse.touch ? 18 : 12);
    const top = (mouse.touch && above >= 6) || my + 18 + tip.offsetHeight > area.height - 6 ? above : my + 18;
    tip.style.left = `${stage.offsetLeft + Math.max(6, left)}px`;
    tip.style.top = `${stage.offsetTop + Math.max(6, top)}px`;
    dot.hidden = !mouse.touch;
    dot.style.left = `${stage.offsetLeft + mx}px`;
    dot.style.top = `${stage.offsetTop + my}px`;
  }

  function point(e) {
    const queued = mouse?.queued;
    mouse = { x: e.clientX, y: e.clientY, touch: e.pointerType === "touch", queued: true };
    if (queued) return;
    requestAnimationFrame(() => {
      if (mouse) mouse.queued = false;
      showTip();
    });
  }
  function unpoint() {
    if (!mouse) return;
    mouse = null;
    showTip();
  }
  stage.addEventListener("pointermove", point);
  stage.addEventListener("pointerdown", point);
  // Mouse: some ao sair do mapa. Dedo: fica até tocar em outro lugar ou rolar a página.
  stage.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && unpoint());
  stage.addEventListener("pointercancel", unpoint);
  document.addEventListener("pointerdown", (e) => !stage.contains(e.target) && unpoint());
  addEventListener("scroll", () => mouse?.touch && unpoint(), { passive: true });

  // ---------- Expandir ----------

  // No celular, expandir entra no histórico: o botão Voltar fecha o mapa em vez do app.
  const mobile = document.documentElement.classList.contains("mobile");

  function expand(on = !card.classList.contains("map-expanded")) {
    if (mobile && on) history.pushState({ map: true }, "");
    if (mobile && !on && history.state?.map) return history.back(); // o popstate abaixo fecha
    setExpanded(on);
  }
  if (mobile) addEventListener("popstate", () => card.classList.contains("map-expanded") && setExpanded(false));

  function setExpanded(on) {
    card.classList.toggle("map-expanded", on);
    labelGrow(on);
    mouse = null;
    resize();
  }
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && card.classList.contains("map-expanded")) expand(false);
  });

  /** O cartão mudou de tamanho; diferença pequena o CSS resolve. */
  function resize() {
    const { clientWidth: w, clientHeight: ht } = stage;
    const changed = w && ht && (Math.abs(w / size[0] - 1) > 0.1 || Math.abs(ht / size[1] - 1) > 0.1);
    if (!changed || !scene) return;
    if (!scene.layer || timer) {
      measure();
      return layout();
    }
    if (layer === "temp") {
      measure();
      layout();
      return load();
    }
    draw();
  }

  // ---------- Para o Painel ----------

  scheme.addEventListener("change", () => scene && !timer && load());
  setInterval(updateTime, 60000);
  if (fixed) {
    stage.style.aspectRatio = fixed.view.join("/");
    new ResizeObserver(resize).observe(stage);
  }

  return {
    /** Dados ou local novos. Sem mudança no mapa aberto, nada é redesenhado. */
    update() {
      if (scene && scene.place !== place()) {
        stop();
        scene = next = null;
      }
      if (!timer) load();
    },
    resize,
  };
}
