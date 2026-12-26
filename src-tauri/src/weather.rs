//! Previsão e condições atuais via Open-Meteo (gratuita, sem chave).

use crate::{config::Location, net};
use serde_json::Value;

const CURRENT: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,precipitation,weather_code,wind_speed_10m";
const DAILY: &str = "weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,precipitation_probability_max";
pub const OPEN_METEO: &str = "o serviço de previsão (Open-Meteo)";
const RADAR: &str = "o serviço de radar (RainViewer)";

pub async fn get_json(source: &str, url: &str) -> Result<Value, String> {
    let client = net::client(30);
    net::send(source, || client.get(url))
        .await?
        .json::<Value>()
        .await
        .map_err(|e| net::friendly(source, &e))
}

/// Devolve o JSON da Open-Meteo como está; o frontend lê `current` e `daily`.
pub async fn fetch(loc: &Location) -> Result<Value, String> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current={CURRENT}&daily={DAILY}&timezone=auto&forecast_days=7",
        loc.lat, loc.lon
    );
    get_json(OPEN_METEO, &url).await
}

/// Quadros de radar recentes da RainViewer (gratuita, sem chave, zoom máximo 7).
/// Devolve `{ host, frames: [{ time, path }] }`, do mais antigo ao mais novo.
pub async fn radar_frames() -> Result<Value, String> {
    let body = get_json(RADAR, "https://api.rainviewer.com/public/weather-maps.json").await?;
    let frames = body["radar"]["past"].as_array().cloned().unwrap_or_default();
    if frames.is_empty() {
        return Err("O radar não tem imagens recentes.".into());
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
    let body = get_json("a busca de cidades (Open-Meteo)", url.as_str()).await?;
    Ok(body.get("results").cloned().unwrap_or_else(|| Value::Array(vec![])))
}
