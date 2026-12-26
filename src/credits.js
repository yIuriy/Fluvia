// Fontes e créditos (fim de Configurações). Os links abrem no navegador (plugin opener).
// Open-Meteo, RainViewer, Esri e OpenStreetMap pedem crédito visível: não remova.
import { version } from "../package.json";
import { h } from "./dom.js";

const REPO = "https://github.com/yIuriy/Fluvia";
const SOURCES = [
  ["Previsão e mapa de temperatura", ["Open-Meteo", "https://open-meteo.com"], " (CC BY 4.0)"],
  ["Radar de chuva", ["RainViewer", "https://www.rainviewer.com"]],
  ["Infravermelho e nuvens", ["NASA GIBS", "https://nasa-gibs.github.io/gibs-api-docs/"], ", satélite GOES-East (NOAA)"],
  ["Umidade do solo", ["NASA SMAP", "https://smap.jpl.nasa.gov"], ", pelo GIBS"],
  ["Mapa de fundo", ["Esri", "https://www.esri.com"], " e parceiros"],
  ["Nível do rio e chuva", ["ANA", "https://www.snirh.gov.br/hidrotelemetria/"]],
  ["Estação meteorológica", ["Defesa Civil RS", "https://redehidrometeorologica.defesacivil.rs.gov.br"], " ou ", ["Aviation Weather Center", "https://aviationweather.gov"]],
  ["Alertas", ["INMET", "https://avisos.inmet.gov.br"], ", ", ["CEMADEN", "https://painelalertas.cemaden.gov.br"], " e ", ["Defesa Civil", "https://www.gov.br/mdr/pt-br/assuntos/protecao-e-defesa-civil"]],
  ["Nome e busca de lugares", ["© OpenStreetMap", "https://www.openstreetmap.org/copyright"], " e Open-Meteo"],
  ["Localização pela internet", ["ipwho.is", "https://ipwhois.io"]],
];

const link = ([text, href]) => h("a", { href, target: "_blank", rel: "noopener noreferrer", title: href }, text);

export function credits() {
  return h(
    "section",
    { class: "credits" },
    h("h2", {}, "Fontes e créditos"),
    h("dl", {}, SOURCES.map(([what, ...who]) =>
      h("div", {}, h("dt", {}, what), h("dd", {}, who.map((w) => (Array.isArray(w) ? link(w) : w)))))),
    h("p", { class: "muted small" }, "Os dados pertencem às suas fontes, que não têm ligação com o Fluvia."),
    h("p", { class: "small" }, `Fluvia ${version}, feito por `, link(["yIuriy", "https://github.com/yIuriy"]), " · ", link(["Código no GitHub", REPO]), " (licença MIT)"),
  );
}
