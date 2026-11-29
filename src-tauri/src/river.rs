//! Telemetria da ANA (ServiceANA.asmx, sem cadastro, respostas em XML):
//! nível dos rios e chuva medida, em intervalos de 15 min.

use crate::config;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    time::{Duration, SystemTime},
};
use tauri::AppHandle;

const BASE: &str = "https://telemetriaws1.ana.gov.br/ServiceANA.asmx";
/// A lista de estações (~4 MB de XML) muda pouco; fica em cache por uma semana.
const STATIONS_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// v2: inclui estações só de chuva (pluviométricas).
const STATIONS_FILE: &str = "estacoes_ana_v2.json";

#[derive(Clone, Serialize, Deserialize)]
pub struct Station {
    pub code: String,
    pub name: String,
    pub river: String,
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    /// `true` se mede nível de rio (fluviométrica). Códigos que começam com 0 são só de chuva.
    #[serde(default)]
    pub fluvio: bool,
    #[serde(default)]
    pub distance_km: f64,
}

/// Uma leitura: hora local de Brasília ("2026-11-28T21:00:00"), nível (cm) e chuva (mm no intervalo).
struct Reading {
    time: String,
    level: Option<f64>,
    rain: Option<f64>,
}

async fn get_text(url: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("falha ao acessar a ANA: {e}"))?
        .text()
        .await
        .map_err(|e| format!("resposta inválida da ANA: {e}"))
}

fn child_text(node: roxmltree::Node<'_, '_>, tag: &str) -> String {
    node.children()
        .find(|c| c.tag_name().name() == tag)
        .and_then(|c| c.text())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn parse_xml(xml: &str) -> Result<roxmltree::Document<'_>, String> {
    roxmltree::Document::parse(xml).map_err(|e| format!("XML inválido da ANA: {e}"))
}

fn parse_stations(xml: &str) -> Result<Vec<Station>, String> {
    let doc = parse_xml(xml)?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in doc.descendants().filter(|n| n.tag_name().name() == "Table") {
        let code = child_text(t, "CodEstacao");
        if code.is_empty() || !seen.insert(code.clone()) {
            continue;
        }
        let (Ok(lat), Ok(lon)) = (
            child_text(t, "Latitude").parse::<f64>(),
            child_text(t, "Longitude").parse::<f64>(),
        ) else {
            continue;
        };
        out.push(Station {
            name: child_text(t, "NomeEstacao"),
            river: child_text(t, "NomeRio"),
            city: child_text(t, "Municipio-UF"),
            fluvio: !code.starts_with('0'),
            code,
            lat,
            lon,
            distance_km: 0.0,
        });
    }
    Ok(out)
}

/// Lista de estações telemétricas ativas, do cache em disco ou da ANA.
async fn stations(app: &AppHandle) -> Result<Vec<Station>, String> {
    let dir = config::dir(app);
    let path = dir.join(STATIONS_FILE);
    let fresh = fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < STATIONS_MAX_AGE);
    if fresh {
        if let Some(list) = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
        {
            return Ok(list);
        }
    }
    let xml = get_text(&format!("{BASE}/ListaEstacoesTelemetricas?statusEstacoes=0&origem=0")).await?;
    let list = parse_stations(&xml)?;
    let _ = fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string(&list) {
        let _ = fs::write(&path, text);
    }
    Ok(list)
}

pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6371.0 * a.sqrt().asin()
}

/// Estações mais próximas de um ponto, ordenadas pela distância.
/// `fluvio_only` deixa só as que medem nível de rio.
pub async fn nearby(
    app: &AppHandle,
    lat: f64,
    lon: f64,
    limit: usize,
    fluvio_only: bool,
) -> Result<Vec<Station>, String> {
    let mut list = stations(app).await?;
    list.retain(|s| s.fluvio || !fluvio_only);
    for s in &mut list {
        s.distance_km = haversine_km(lat, lon, s.lat, s.lon);
    }
    list.sort_by(|a, b| a.distance_km.total_cmp(&b.distance_km));
    list.truncate(limit);
    Ok(list)
}

/// Estação de nível mais próxima (até `max_km`) que está mandando leituras.
/// A mais próxima nem sempre transmite, então testa as 10 primeiras em ordem.
pub async fn nearest_with_data(app: &AppHandle, lat: f64, lon: f64, max_km: f64) -> Result<Option<Station>, String> {
    for s in nearby(app, lat, lon, 10, true).await? {
        if s.distance_km > max_km {
            break;
        }
        if fetch_levels(&s.code, 48).await.is_ok() {
            return Ok(Some(s));
        }
    }
    Ok(None)
}

/// Estação mais próxima (até `max_km`) que está mandando dados de chuva, com a série do período.
pub async fn nearest_rain(
    app: &AppHandle,
    lat: f64,
    lon: f64,
    max_km: f64,
    hours: i64,
) -> Result<Option<(Station, Vec<(String, f64)>)>, String> {
    for s in nearby(app, lat, lon, 12, false).await? {
        if s.distance_km > max_km {
            break;
        }
        if let Ok(series) = fetch_rain(&s.code, hours).await {
            return Ok(Some((s, series)));
        }
    }
    Ok(None)
}

fn parse_time(t: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").ok()
}

/// Leituras das últimas `hours` horas (contadas a partir da leitura mais recente), em ordem cronológica.
async fn fetch_readings(code: &str, hours: i64) -> Result<Vec<Reading>, String> {
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("código de estação inválido: {code}"));
    }
    let now = chrono::Local::now();
    let start = now - chrono::TimeDelta::hours(hours);
    let url = format!(
        "{BASE}/DadosHidrometeorologicos?codEstacao={code}&dataInicio={}&dataFim={}",
        start.format("%d/%m/%Y"),
        now.format("%d/%m/%Y")
    );
    let xml = get_text(&url).await?;
    let doc = parse_xml(&xml)?;
    let mut out: Vec<Reading> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "DadosHidrometereologicos")
        .filter_map(|n| {
            let time = child_text(n, "DataHora");
            (time.len() >= 16).then(|| Reading {
                time: time.replacen(' ', "T", 1),
                level: child_text(n, "Nivel").parse().ok(),
                rain: child_text(n, "Chuva").parse().ok(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.time.cmp(&b.time));
    out.dedup_by(|a, b| a.time == b.time);
    // A ANA devolve dias inteiros; corta no período pedido a partir da última leitura.
    if let Some(last) = out.last().and_then(|r| parse_time(&r.time)) {
        let cutoff = last - chrono::TimeDelta::hours(hours);
        out.retain(|r| parse_time(&r.time).is_some_and(|t| t >= cutoff));
    }
    Ok(out)
}

/// Nível (cm) do período: `[("2026-11-28T21:00:00", 104.0), ...]`.
pub async fn fetch_levels(code: &str, hours: i64) -> Result<Vec<(String, f64)>, String> {
    let out: Vec<_> = fetch_readings(code, hours)
        .await?
        .into_iter()
        .filter_map(|r| r.level.map(|v| (r.time, v)))
        .collect();
    if out.is_empty() {
        return Err("a estação não enviou leituras de nível no período".into());
    }
    Ok(out)
}

/// Chuva (mm por intervalo de 15 min) do período.
pub async fn fetch_rain(code: &str, hours: i64) -> Result<Vec<(String, f64)>, String> {
    let out: Vec<_> = fetch_readings(code, hours)
        .await?
        .into_iter()
        .filter_map(|r| r.rain.map(|v| (r.time, v)))
        .collect();
    if out.is_empty() {
        return Err("a estação não enviou dados de chuva no período".into());
    }
    Ok(out)
}
