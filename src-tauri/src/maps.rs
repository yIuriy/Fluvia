//! Mapas do Painel além do radar: imagens de satélite da NASA (GIBS) e temperatura da Open-Meteo.
//! Tudo é gratuito e sem chave, e só é buscado quando a pessoa abre o mapa.

use crate::{config::Location, net, weather};
use chrono::{Duration, Utc};
use serde_json::{json, Value};
use std::{collections::HashMap, f64::consts::PI, sync::Mutex};

const NASA: &str = "a NASA";
const GIBS: &str = "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best";

struct Layer {
    id: &'static str,
    zoom: u8,
    /// Até quantos dias atrás procurar a última imagem.
    days: i64,
    /// Imagem do satélite GOES-East, que só enxerga as Américas.
    goes: bool,
}

fn layer(key: &str) -> Option<Layer> {
    Some(match key {
        "ir" => Layer { id: "GOES-East_ABI_Band13_Clean_Infrared", zoom: 6, days: 1, goes: true },
        "clouds" => Layer { id: "GOES-East_ABI_GeoColor", zoom: 7, days: 1, goes: true },
        "soil" => Layer { id: "SMAP_L4_Analyzed_Surface_Soil_Moisture", zoom: 6, days: 90, goes: false },
        _ => return None,
    })
}

/// Última data de um `<Domain>` da NASA: intervalos "início/fim/passo" ou datas soltas, por vírgula.
fn last_time(xml: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let domain = doc.descendants().find(|n| n.tag_name().name() == "Domain")?.text()?;
    let last = domain.trim().rsplit(',').next()?;
    let mut parts = last.split('/');
    let start = parts.next()?;
    let time = parts.next().unwrap_or(start).trim();
    (!time.is_empty()).then(|| time.to_string())
}

/// Imagem mais recente da camada: `{ time, zoom, url }`, com {z}, {y} e {x} para trocar na URL.
pub async fn image(key: &str, loc: &Location) -> Result<Value, String> {
    let l = layer(key).ok_or("Mapa desconhecido.")?;
    if l.goes && !(-135.0..=-15.0).contains(&loc.lon) {
        return Err("O satélite GOES-East só cobre as Américas.".into());
    }
    let today = Utc::now().date_naive();
    let (from, to) = (today - Duration::days(l.days), today + Duration::days(1));
    let set = format!("GoogleMapsCompatible_Level{}", l.zoom);
    let url = format!("{GIBS}/1.0.0/{}/default/{set}/all/{from}--{to}.xml", l.id);
    let client = net::client(20);
    let xml = net::send(NASA, || client.get(&url))
        .await?
        .text()
        .await
        .map_err(|e| net::friendly(NASA, &e))?;
    let time = last_time(&xml).ok_or("A NASA não tem imagens recentes deste mapa.")?;
    let url = format!("{GIBS}/{}/default/{time}/{set}/{{z}}/{{y}}/{{x}}.png", l.id);
    Ok(json!({ "time": time, "zoom": l.zoom, "url": url }))
}

// ---------- Temperatura ----------
// Os pontos ficam numa malha fixa, contada a partir do local: (0, 0) é o próprio local.
// Expandir o mapa busca só os pontos que ainda não vieram.

/// Distância entre pontos, em tiles do zoom 7 (~70 km no RS).
const STEP: f64 = 0.25;
/// Pontos por pedido: cobre com folga um mapa em tela cheia.
const MAX_AREA: usize = 600;
/// Pontos por hora. A Open-Meteo conta cada ponto como uma consulta e tem limite diário;
/// isto garante que o mapa nunca derrube também a previsão.
const MAX_POINTS: usize = 2000;

type Point = (i32, i32);

#[derive(Default)]
pub struct Temps {
    place: (f64, f64),
    times: Vec<i64>,
    /// Temperatura do solo e do ar, uma por hora.
    points: HashMap<Point, [Vec<Value>; 2]>,
}

impl Temps {
    /// Outro local ou outra hora: recomeça do zero.
    fn renew(&mut self, loc: &Location, now: i64) {
        let place = (loc.lat, loc.lon);
        if self.place != place || self.times.first().is_some_and(|t| now >= t + 3600) {
            *self = Temps { place, ..Default::default() };
        }
    }

    /// Guarda a resposta da Open-Meteo para `keys`. `None` se ela não tem o formato esperado.
    fn add(&mut self, keys: &[Point], body: &Value) -> Option<()> {
        let list = body.as_array().filter(|l| l.len() == keys.len())?;
        let times: Vec<i64> = list.first()?["hourly"]["time"].as_array()?.iter().filter_map(Value::as_i64).collect();
        if times.is_empty() {
            return None;
        }
        if self.times != times {
            // Virou a hora entre um pedido e outro: os pontos antigos não combinam mais.
            self.points.clear();
            self.times = times;
        }
        for (key, item) in keys.iter().zip(list) {
            let hours = |name: &str| (0..self.times.len()).map(|h| item["hourly"][name][h].clone()).collect();
            self.points.insert(*key, [hours("soil_temperature_0cm"), hours("temperature_2m")]);
        }
        Some(())
    }

    /// `{ x0, y0, nx, ny, step, times, soil: [[um valor por ponto] por hora], air: idem }`,
    /// ou `None` se falta algum ponto.
    fn view(&self, area: [i32; 4]) -> Option<Value> {
        let points: Vec<_> = keys(area).iter().map(|k| self.points.get(k)).collect::<Option<_>>()?;
        let by_hour = |kind: usize| -> Vec<Vec<&Value>> {
            (0..self.times.len()).map(|h| points.iter().map(|p| &p[kind][h]).collect()).collect()
        };
        let [x0, y0, x1, y1] = area;
        Some(json!({
            "x0": x0, "y0": y0, "nx": x1 - x0 + 1, "ny": y1 - y0 + 1, "step": STEP,
            "times": self.times, "soil": by_hour(0), "air": by_hour(1),
        }))
    }
}

/// Pontos da área [x0, y0, x1, y1], linha a linha a partir do noroeste.
fn keys([x0, y0, x1, y1]: [i32; 4]) -> Vec<Point> {
    (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).collect()
}

/// Latitude e longitude de um ponto da malha, que é regular no mapa (Web Mercator), não em graus.
fn position(loc: &Location, (dx, dy): Point) -> (f64, f64) {
    let n = 128.0; // tiles por lado no zoom 7
    let lat = loc.lat.to_radians();
    let x = (loc.lon + 180.0) / 360.0 * n + dx as f64 * STEP;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * n + dy as f64 * STEP;
    let lat = (PI * (1.0 - 2.0 * y.clamp(0.0, n) / n)).sinh().atan().to_degrees();
    (lat, (x / n * 360.0).rem_euclid(360.0) - 180.0)
}

/// Temperatura de agora até 24 h à frente nos pontos da área (ver `Temps::view`).
pub async fn temperature(store: &Mutex<Temps>, loc: &Location, area: [i32; 4]) -> Result<Value, String> {
    let [x0, y0, x1, y1] = area;
    let size = |a: i32, b: i32| (i64::from(b) - i64::from(a) + 1).max(0) as usize;
    if !(1..=MAX_AREA).contains(&size(x0, x1).saturating_mul(size(y0, y1))) {
        return Err("Área grande demais para o mapa de temperatura.".into());
    }
    // A segunda volta só acontece se a hora virar no meio do caminho.
    for _ in 0..2 {
        let missing: Vec<Point> = {
            let mut temps = store.lock().unwrap();
            temps.renew(loc, Utc::now().timestamp());
            let missing: Vec<_> = keys(area).into_iter().filter(|k| !temps.points.contains_key(k)).collect();
            if temps.points.len() + missing.len() > MAX_POINTS {
                return Err("O mapa de temperatura chegou ao limite de buscas desta hora. Tente mais tarde.".into());
            }
            missing
        };
        if !missing.is_empty() {
            let at: Vec<_> = missing.iter().map(|k| position(loc, *k)).collect();
            let join = |f: fn(&(f64, f64)) -> f64| at.iter().map(|p| format!("{:.2}", f(p))).collect::<Vec<_>>().join(",");
            let url = format!(
                "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&hourly=temperature_2m,soil_temperature_0cm&forecast_hours=25&timeformat=unixtime",
                join(|p| p.0),
                join(|p| p.1)
            );
            let mut body = weather::get_json(weather::OPEN_METEO, &url).await?;
            if missing.len() == 1 {
                body = json!([body]); // um ponto só vem sem a lista
            }
            let mut temps = store.lock().unwrap();
            if temps.place == (loc.lat, loc.lon) {
                temps
                    .add(&missing, &body)
                    .ok_or_else(|| net::unexpected(weather::OPEN_METEO, "malha de temperatura"))?;
            }
        }
        if let Some(view) = store.lock().unwrap().view(area) {
            return Ok(view);
        }
    }
    Err("Não foi possível montar o mapa de temperatura.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain(d: &str) -> Option<String> {
        last_time(&format!(
            "<Domains xmlns:ows='http://www.opengis.net/ows/1.1'><DimensionDomain><ows:Identifier>time</ows:Identifier><Domain>{d}</Domain></DimensionDomain></Domains>"
        ))
    }

    #[test]
    fn ultima_imagem_da_nasa() {
        let two = "2026-12-25/2026-12-25T19:20:00Z/PT10M,2026-12-25T20:00:00Z/2026-12-26T18:30:00Z/PT10M";
        assert_eq!(domain(two).as_deref(), Some("2026-12-26T18:30:00Z"));
        assert_eq!(domain("2026-12-01/2026-12-20/P1D,2026-12-23").as_deref(), Some("2026-12-23"));
        assert_eq!(domain(""), None);
        assert_eq!(last_time("<html>erro"), None);
    }

    #[test]
    fn malha_parte_do_local() {
        let loc = Location { name: "Porto Alegre".into(), lat: -30.03, lon: -51.23 };
        let (lat, lon) = position(&loc, (0, 0));
        assert!((lat - loc.lat).abs() < 1e-6 && (lon - loc.lon).abs() < 1e-6, "{lat} {lon}");
        let nw = position(&loc, (-4, -4));
        assert!(nw.0 > lat && (lon - nw.1 - 360.0 / 128.0).abs() < 1e-6, "4 passos = 1 tile a noroeste");
        assert_eq!(keys([-1, 0, 0, 1]), [(-1, 0), (0, 0), (-1, 1), (0, 1)]);
    }

    #[test]
    fn temperatura_junta_pedidos_e_recomeca_quando_a_hora_vira() {
        let p = |start: i64, a: f64| json!({ "hourly": { "time": [start, start + 3600], "temperature_2m": [a, a + 1.0], "soil_temperature_0cm": [a, null] } });
        let loc = Location { name: "X".into(), lat: -30.0, lon: -51.0 };
        let mut t = Temps::default();
        t.renew(&loc, 7200);
        t.add(&[(0, 0)], &json!([p(7200, 10.0)])).unwrap();
        assert!(t.view([0, 0, 1, 0]).is_none(), "falta um ponto");
        t.add(&[(1, 0)], &json!([p(7200, 20.0)])).unwrap();
        let v = t.view([0, 0, 1, 0]).unwrap();
        assert_eq!(v["air"], json!([[10.0, 20.0], [11.0, 21.0]]));
        assert_eq!(v["soil"][1], json!([null, null]));
        t.renew(&loc, 10799);
        assert_eq!(t.points.len(), 2, "mesma hora: mantém");
        t.add(&[(2, 0)], &json!([p(10800, 5.0)])).unwrap();
        assert_eq!(t.points.len(), 1, "resposta de outra hora descarta os antigos");
        t.renew(&loc, 14400);
        assert!(t.points.is_empty());
        assert!(t.add(&[(0, 0)], &json!({ "error": true })).is_none());
    }
}
