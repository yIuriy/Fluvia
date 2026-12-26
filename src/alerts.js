// Alertas: faixa no topo do Painel e widget (INMET, CEMADEN, Defesa Civil e cotas do rio).
// Falha ao consultar nunca aparece como "sem alertas": o usuário precisa saber que não foi verificado.
import { h } from "./dom.js";
import { groupAlerts } from "./alert-groups.js";
import "./alerts.css";

const DAY = 864e5;
const when = (ms) =>
  new Date(ms).toLocaleString("pt-BR", { weekday: "short", day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
const list = (items) => new Intl.ListFormat("pt-BR").format([...new Set(items)]);

function period(a) {
  if (a.source === "ANA") return `Leitura de ${when(a.start)}`;
  if (a.start > Date.now()) return a.end ? `De ${when(a.start)} a ${when(a.end)}` : `A partir de ${when(a.start)}`;
  return a.end ? `Até ${when(a.end)}` : "Em vigor agora";
}

/** Um alerta: o período. Vários (leves, em dias diferentes): "hoje, seg. e ter.". */
function periods(alerts) {
  if (alerts.length === 1 || alerts.some((a) => !a.start || !a.end)) return period(alerts[0]);
  const today = new Date().setHours(0, 0, 0, 0);
  const days = new Set();
  for (const a of alerts) {
    for (let t = new Date(Math.max(a.start, today)).setHours(12, 0, 0, 0); t - DAY / 2 < a.end; t += DAY) days.add(t);
  }
  return list(
    [...days].sort().map((t) => (t < today + DAY ? "hoje" : new Date(t).toLocaleDateString("pt-BR", { weekday: "short" }))),
  );
}

/** Avisos iguais em dias diferentes viram um só: devolve listas de alertas, uma por cartão. */
function splitSame(group) {
  const same = new Map();
  for (const a of group) {
    const key = [a.source, a.event, a.level_name, a.description].join("|");
    same.set(key, [...(same.get(key) ?? []), a]);
  }
  return [...same.values()];
}

// Partes abertas: a lista é redesenhada a cada consulta e não pode fechar sozinha.
const opened = new Set();

/** <details> que lembra se estava aberto. */
function foldable(key, cls, summary, ...content) {
  const el = h("details", { class: cls, open: opened.has(key) }, h("summary", {}, summary), ...content);
  el.addEventListener("toggle", () => (el.open ? opened.add(key) : opened.delete(key)));
  return el;
}

/** Cartão de um alerta, com a cor e o selo da gravidade dele. `brief`: texto só ao abrir. */
function card(alerts, brief = false) {
  const [a] = alerts;
  const text = a.description && h("p", {}, a.description);
  const advice = [...new Set(alerts.flatMap((x) => x.advice))];
  const tips = advice.length > 0 && h("ul", {}, advice.map((t) => h("li", {}, t)));
  return h(
    "article",
    { class: `alert level-${a.level}` },
    h("header", {}, h("h2", {}, a.event), h("span", { class: "alert-level" }, a.level_name)),
    h("p", { class: "alert-when" }, `${periods(alerts)} · ${a.source}`),
    !brief && text,
    brief
      ? (text || tips) && foldable(`d:${a.key}`, "", "Detalhes", text, tips)
      : tips && foldable(`d:${a.key}`, "", "O que fazer", tips),
  );
}

const note = (text, cls = "") => h("p", { class: `alert-note ${cls}` }, text);

/** Separa o que fica em destaque (`shown`) do resto (`others`); cada item é uma lista de alertas iguais. */
function pick(data) {
  const now = Date.now();
  const items = data.items.filter((a) => !a.end || a.end > now);
  // Todo perigo grave fica visível, pelo alerta mais grave dele. Os outros alertas do mesmo perigo
  // e os leves (comuns no verão) ficam na lista "Mais N alertas", cada um no seu cartão.
  const groups = groupAlerts(items).map(splitSame);
  const serious = groups.filter(([[a]]) => a.level > 1);
  const top = serious.length ? serious : groups.slice(0, 1);
  const shown = top.map(([first]) => first);
  const others = groups.flat().filter((c) => !shown.includes(c)).sort(([a], [b]) => b.level - a.level);
  return { shown, others };
}

/** Aviso sobre a consulta: falhou, ainda não terminou ou não há alertas. */
function status(data, empty) {
  const failed = data.sources.filter((s) => s.error);
  if (data.outside) return note("Os alertas só cobrem o Brasil.");
  if (data.error) return note(`Não foi possível verificar os alertas. ${data.error}`, "error");
  if (failed.length) {
    return note(`Não foi possível verificar os alertas agora (${list(failed.map((s) => s.name))}). ${failed.map((s) => s.error).join(" ")}`, "error");
  }
  if (data.sources.some((s) => !s.ok_at)) return note("Verificando alertas…");
  return empty ? note(`Nenhum alerta para ${data.place}. Fontes: ${list(data.sources.map((s) => s.name))}.`) : null;
}

const dot = ([a]) => h("span", { class: `alert-dot level-${a.level}` }, a.event);

/** Desenha os alertas dentro de `root`. `data` é o payload de `alerts-updated` (null = ainda verificando). */
export function renderAlerts(root, data) {
  root.hidden = data?.enabled === false;
  if (root.hidden) return root.replaceChildren();
  if (!data) return root.replaceChildren(note("Verificando alertas…"));

  const { shown, others } = pick(data);
  const out = shown.map((c) => card(c, c[0].level === 1));
  if (others.length) {
    const summary = h(
      "span",
      { class: "alert-others" },
      h("b", {}, `Mais ${others.length} ${others.length === 1 ? "alerta" : "alertas"}`),
      others.map(dot),
    );
    out.push(foldable("others", "alert-rest", summary, others.map((c) => card(c))));
  }
  root.replaceChildren(...[...out, status(data, !shown.length)].filter(Boolean));
}

/** Widget: os mesmos destaques, com o texto cortado; o resto vira uma linha por alerta. */
export function renderAlertsWidget(root, data) {
  const head = h("header", { class: "place" }, "Alertas");
  if (!data) return root.replaceChildren(head, note("Verificando alertas…"));
  if (data.enabled === false) return root.replaceChildren(head, note("Desligados em Configurações › Alertas."));
  const { shown, others } = pick(data);
  const brief = (alerts) => {
    const [a] = alerts;
    return h(
      "article",
      { class: `alert level-${a.level}` },
      h("header", {}, h("h2", {}, a.event), h("span", { class: "alert-level" }, a.level_name)),
      h("p", { class: "alert-when" }, `${periods(alerts)} · ${a.source}`),
      a.level > 1 && a.description && h("p", { class: "alert-text", title: a.description }, a.description),
    );
  };
  root.replaceChildren(
    ...[head, ...shown.map(brief), others.length > 0 && h("div", { class: "alert-dots" }, others.map(dot)), status(data, !shown.length)].filter(Boolean),
  );
}
