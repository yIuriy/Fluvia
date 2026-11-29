//! Detecção automática da localização.
//! 1º: serviço de localização do Windows (preciso; exige "Localização" ligada nas configurações de privacidade).
//! 2º: localização aproximada pelo IP (ipwho.is, nível de cidade).

use crate::config::Location;
use serde_json::Value;
use std::time::Duration;

const USER_AGENT: &str = "AppClima/0.1 (widget de clima para desktop)";

pub async fn detect() -> Result<Location, String> {
    match windows_position().await {
        Ok((lat, lon)) => {
            let name = place_name(lat, lon).await.unwrap_or_else(|_| "Minha localização".into());
            Ok(Location { name, lat, lon })
        }
        Err(e) => {
            eprintln!("localização do Windows indisponível ({e}); usando IP");
            ip_location().await
        }
    }
}

async fn windows_position() -> Result<(f64, f64), String> {
    let task = tauri::async_runtime::spawn_blocking(windows_geolocator);
    tokio::time::timeout(Duration::from_secs(15), task)
        .await
        .map_err(|_| "tempo esgotado".to_string())?
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn windows_geolocator() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::Geolocator;
    let pos = Geolocator::new()
        .and_then(|g| g.GetGeopositionAsync())
        .and_then(|op| op.join())
        .and_then(|p| p.Coordinate())
        .and_then(|c| c.Point())
        .and_then(|p| p.Position())
        .map_err(|e| e.message().to_string())?;
    Ok((pos.Latitude, pos.Longitude))
}

#[cfg(not(windows))]
fn windows_geolocator() -> Result<(f64, f64), String> {
    Err("só disponível no Windows".into())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

async fn get_json(url: reqwest::Url) -> Result<Value, String> {
    client()?
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

/// Nome da cidade a partir das coordenadas (Nominatim / OpenStreetMap).
async fn place_name(lat: f64, lon: f64) -> Result<String, String> {
    let url = reqwest::Url::parse_with_params(
        "https://nominatim.openstreetmap.org/reverse",
        &[
            ("format", "jsonv2"),
            ("zoom", "10"),
            ("accept-language", "pt"),
            ("lat", &lat.to_string()),
            ("lon", &lon.to_string()),
        ],
    )
    .map_err(|e| e.to_string())?;
    let body = get_json(url).await?;
    let addr = &body["address"];
    ["city", "town", "village", "municipality"]
        .iter()
        .find_map(|k| addr[k].as_str())
        .or_else(|| body["name"].as_str())
        .map(str::to_string)
        .ok_or_else(|| "sem nome para o local".into())
}

async fn ip_location() -> Result<Location, String> {
    let url = reqwest::Url::parse("https://ipwho.is/?fields=success,city,latitude,longitude")
        .map_err(|e| e.to_string())?;
    let body = get_json(url).await.map_err(|e| format!("falha ao localizar pelo IP: {e}"))?;
    match (body["success"].as_bool(), body["latitude"].as_f64(), body["longitude"].as_f64()) {
        (Some(true), Some(lat), Some(lon)) => Ok(Location {
            name: body["city"].as_str().unwrap_or("Minha localização").to_string(),
            lat,
            lon,
        }),
        _ => Err("não foi possível localizar pelo IP".into()),
    }
}
