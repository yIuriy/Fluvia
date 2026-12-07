//! Detecção automática da localização.
//! 1º: localização do aparelho. No PC, o serviço do Windows (exige "Localização" ligada nas
//!     configurações de privacidade). No celular, o GPS (o Android pede permissão na 1ª vez).
//! 2º: localização aproximada pelo IP (ipwho.is, nível de cidade).

use crate::{config::Location, net};
use serde_json::Value;
use std::time::Duration;
use tauri::AppHandle;

pub async fn detect(app: &AppHandle) -> Result<Location, String> {
    match device_position(app).await {
        Ok((lat, lon)) => {
            let name = place_name(lat, lon).await.unwrap_or_else(|_| "Minha localização".into());
            Ok(Location { name, lat, lon })
        }
        Err(e) => {
            eprintln!("localização do aparelho indisponível ({e}); usando IP");
            ip_location().await
        }
    }
}

/// Roda a leitura (bloqueante) fora da thread assíncrona, com limite de tempo.
async fn with_timeout<F>(read: F) -> Result<(f64, f64), String>
where
    F: FnOnce() -> Result<(f64, f64), String> + Send + 'static,
{
    let task = tauri::async_runtime::spawn_blocking(read);
    tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .map_err(|_| "tempo esgotado".to_string())?
        .map_err(|e| e.to_string())?
}

#[cfg(desktop)]
async fn device_position(_app: &AppHandle) -> Result<(f64, f64), String> {
    with_timeout(windows_geolocator).await
}

/// GPS do celular. Pede a permissão de localização se ainda não foi concedida.
#[cfg(mobile)]
async fn device_position(app: &AppHandle) -> Result<(f64, f64), String> {
    let app = app.clone();
    with_timeout(move || {
        use tauri::plugin::PermissionState;
        use tauri_plugin_geolocation::{GeolocationExt, PermissionType, PositionOptions};
        let geo = app.geolocation();
        let granted = |s: &tauri_plugin_geolocation::PermissionStatus| {
            s.location == PermissionState::Granted || s.coarse_location == PermissionState::Granted
        };
        let mut status = geo.check_permissions().map_err(|e| e.to_string())?;
        if !granted(&status) {
            status = geo
                .request_permissions(Some(vec![PermissionType::Location]))
                .map_err(|e| e.to_string())?;
        }
        if !granted(&status) {
            return Err("permissão de localização negada".into());
        }
        let pos = geo
            .get_current_position(Some(PositionOptions {
                enable_high_accuracy: false,
                timeout: 15_000,
                maximum_age: 3_600_000,
            }))
            .map_err(|e| e.to_string())?;
        Ok((pos.coords.latitude, pos.coords.longitude))
    })
    .await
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

#[cfg(all(desktop, not(windows)))]
fn windows_geolocator() -> Result<(f64, f64), String> {
    Err("Localização do sistema só disponível no Windows.".into())
}

async fn get_json(source: &str, url: reqwest::Url) -> Result<Value, String> {
    let client = net::client(20);
    net::send(source, || client.get(url.clone()))
        .await?
        .json()
        .await
        .map_err(|e| net::friendly(source, &e))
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
    let body = get_json("o serviço de mapas (OpenStreetMap)", url).await?;
    let addr = &body["address"];
    ["city", "town", "village", "municipality"]
        .iter()
        .find_map(|k| addr[k].as_str())
        .or_else(|| body["name"].as_str())
        .map(str::to_string)
        .ok_or_else(|| "O local não tem nome no mapa.".into())
}

async fn ip_location() -> Result<Location, String> {
    let url = reqwest::Url::parse("https://ipwho.is/?fields=success,city,latitude,longitude")
        .map_err(|e| e.to_string())?;
    let body = get_json("o serviço de localização por IP", url).await?;
    match (body["success"].as_bool(), body["latitude"].as_f64(), body["longitude"].as_f64()) {
        (Some(true), Some(lat), Some(lon)) => Ok(Location {
            name: body["city"].as_str().unwrap_or("Minha localização").to_string(),
            lat,
            lon,
        }),
        _ => Err("Não foi possível descobrir a localização pela internet. Escolha a cidade nas Configurações.".into()),
    }
}
