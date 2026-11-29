//! Observações meteorológicas (METAR) do aeroporto mais próximo que esteja reportando.
//! Fonte: aviationweather.gov (NOAA), gratuita e sem chave. Histórico de ~7 dias.
//! Obs.: o INMET exige token para os dados das estações automáticas; por isso o METAR.

use crate::river::haversine_km;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const API: &str = "https://aviationweather.gov/api/data";
const USER_AGENT: &str = "AppClima/0.1 (widget de clima para desktop)";

#[derive(Clone, Serialize, Deserialize)]
pub struct MetarStation {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub distance_km: f64,
}

async fn get_json(url: reqwest::Url) -> Result<Value, String> {
    let resp = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("falha ao acessar aviationweather.gov: {e}"))?;
    // 204 = sem dados para o pedido.
    if resp.status() == reqwest::StatusCode::NO_CONTENT {
        return Ok(Value::Array(vec![]));
    }
    resp.json().await.map_err(|e| format!("resposta inválida do METAR: {e}"))
}

fn url(path: &str, params: &[(&str, String)]) -> Result<reqwest::Url, String> {
    reqwest::Url::parse_with_params(&format!("{API}/{path}"), params).map_err(|e| e.to_string())
}

/// Aeroporto mais próximo (até ~450 km) que mandou METAR nas últimas 3 h.
pub async fn nearest(lat: f64, lon: f64) -> Result<MetarStation, String> {
    let d = 4.0;
    let bbox = format!("{},{},{},{}", lat - d, lon - d, lat + d, lon + d);
    let info = get_json(url("stationinfo", &[("bbox", bbox), ("format", "json".into())])?).await?;
    let mut candidates: Vec<MetarStation> = info
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| {
            s["siteType"]
                .as_array()
                .is_some_and(|t| t.iter().any(|v| v == "METAR"))
        })
        .filter_map(|s| {
            let (slat, slon) = (s["lat"].as_f64()?, s["lon"].as_f64()?);
            Some(MetarStation {
                id: s["icaoId"].as_str()?.to_string(),
                name: s["site"].as_str().unwrap_or("").to_string(),
                lat: slat,
                lon: slon,
                distance_km: haversine_km(lat, lon, slat, slon),
            })
        })
        .collect();
    candidates.sort_by(|a, b| a.distance_km.total_cmp(&b.distance_km));
    candidates.truncate(20);
    if candidates.is_empty() {
        return Err("nenhum aeroporto com METAR na região".into());
    }
    let ids = candidates.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(",");
    let recent = get_json(url("metar", &[("ids", ids), ("format", "json".into()), ("hours", "3".into())])?).await?;
    let reporting: Vec<&str> = recent
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["icaoId"].as_str())
        .collect();
    candidates
        .into_iter()
        .find(|c| reporting.contains(&c.id.as_str()))
        .ok_or_else(|| "nenhum aeroporto próximo reportou nas últimas 3 h".into())
}

/// Observações das últimas `hours` horas, da mais antiga à mais nova, só com os campos usados.
/// `t` em segundos Unix; temp/dewp em °C; wspd/wgst em nós; altim em hPa; visib em milhas ("6+" = ≥ 10 km).
pub async fn observations(id: &str, hours: u64) -> Result<Vec<Value>, String> {
    let data = get_json(url(
        "metar",
        &[("ids", id.to_string()), ("format", "json".into()), ("hours", hours.to_string())],
    )?)
    .await?;
    let mut obs: Vec<Value> = data
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            json!({
                "t": m["obsTime"], "temp": m["temp"], "dewp": m["dewp"],
                "wdir": m["wdir"], "wspd": m["wspd"], "wgst": m["wgst"],
                "altim": m["altim"], "visib": m["visib"], "cover": m["cover"],
                "raw": m["rawOb"],
            })
        })
        .collect();
    obs.sort_by_key(|o| o["t"].as_i64().unwrap_or(0));
    obs.dedup_by_key(|o| o["t"].as_i64());
    if obs.is_empty() {
        return Err(format!("{id} não reportou no período"));
    }
    Ok(obs)
}
