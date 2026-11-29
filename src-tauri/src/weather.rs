//! Previsão e condições atuais via Open-Meteo (gratuita, sem chave).

use crate::config::Location;
use serde_json::Value;

const CURRENT: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,precipitation,weather_code,wind_speed_10m";
const DAILY: &str = "weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,precipitation_probability_max";

/// Devolve o JSON da Open-Meteo como está; o frontend lê `current` e `daily`.
pub async fn fetch(loc: &Location) -> Result<Value, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current={CURRENT}&daily={DAILY}&timezone=auto&forecast_days=7",
        loc.lat, loc.lon
    );
    reqwest::get(&url)
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("falha ao buscar previsão: {e}"))?
        .json::<Value>()
        .await
        .map_err(|e| format!("resposta inválida da Open-Meteo: {e}"))
}

/// Quadros de radar recentes da RainViewer (gratuita, sem chave, zoom máximo 7).
/// Devolve `{ host, frames: [{ time, path }] }`, do mais antigo ao mais novo.
pub async fn radar_frames() -> Result<Value, String> {
    let body: Value = reqwest::get("https://api.rainviewer.com/public/weather-maps.json")
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("falha ao buscar radar: {e}"))?
        .json()
        .await
        .map_err(|e| format!("resposta inválida do radar: {e}"))?;
    let frames = body["radar"]["past"].as_array().cloned().unwrap_or_default();
    if frames.is_empty() {
        return Err("radar sem imagens recentes".into());
    }
    Ok(serde_json::json!({ "host": body["host"], "frames": frames }))
}

/// Busca cidades pelo nome (geocoding da Open-Meteo). Devolve a lista `results`.
pub async fn search_places(query: &str) -> Result<Value, String> {
    let url = reqwest::Url::parse_with_params(
        "https://geocoding-api.open-meteo.com/v1/search",
        &[("name", query), ("count", "8"), ("language", "pt"), ("format", "json")],
    )
    .map_err(|e| e.to_string())?;
    let body: Value = reqwest::get(url)
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("falha na busca de locais: {e}"))?
        .json()
        .await
        .map_err(|e| format!("resposta inválida da busca de locais: {e}"))?;
    Ok(body.get("results").cloned().unwrap_or_else(|| Value::Array(vec![])))
}
