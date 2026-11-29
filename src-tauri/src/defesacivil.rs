//! Rede Hidrometeorológica da Defesa Civil do RS (~130 estações automáticas, dados a cada 5 min).
//! API GraphQL pública que só aceita o texto EXATO das consultas `Tags_data` e `Historic`
//! (copiadas do site redehidrometeorologica.defesacivil.rs.gov.br para `defesacivil/*.graphql`).
//! Se o site mudar o texto das consultas, a API passa a recusar as nossas: atualize os arquivos.
//!
//! Unidades (as mesmas que o site mostra): temperatura °C, umidade %, pressão hPa,
//! vento km/h, chuva mm, radiação W/m², nível do rio em metros de cota (altitude da água).

use crate::river::haversine_km;
use serde_json::{json, Value};
use std::time::Duration;

const API: &str = "https://redehidrometeorologica.defesacivil.rs.gov.br/graphql";
const USER_AGENT: &str = "AppClima/0.1 (widget de clima para desktop)";
const TAGS_QUERY: &str = include_str!("defesacivil/tags.graphql");
const HISTORIC_QUERY: &str = include_str!("defesacivil/historic.graphql");

async fn post(operation: &str, query: &str, variables: Value) -> Result<Value, String> {
    let body: Value = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(40))
        .build()
        .map_err(|e| e.to_string())?
        .post(API)
        .json(&json!({ "operationName": operation, "query": query, "variables": variables }))
        .send()
        .await
        .map_err(|e| format!("falha ao acessar a Defesa Civil RS: {e}"))?
        .json()
        .await
        .map_err(|e| format!("resposta inválida da Defesa Civil RS: {e}"))?;
    if let Some(msg) = body["errors"][0]["message"].as_str() {
        return Err(format!("Defesa Civil RS: {msg}"));
    }
    Ok(body["data"].clone())
}

/// Todas as estações com os valores atuais.
pub async fn stations() -> Result<Vec<Value>, String> {
    let data = post("Tags_data", TAGS_QUERY, json!({})).await?;
    Ok(data["tags_data"]["qualle_meteorologia"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn parse_local(ts: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(ts, "%Y-%m-%dT%H:%M:%S%.f").ok()
}

/// Estação mais próxima (até `max_km`) que não está em manutenção e mandou dados nas últimas 3 h.
/// Devolve a estação como veio da API, com `distance_km` acrescentado.
pub fn nearest(list: &[Value], lat: f64, lon: f64, max_km: f64) -> Option<Value> {
    let now = chrono::Local::now().naive_local();
    list.iter()
        .filter(|s| s["resource"]["estacao"]["estado"]["manutencao"]["value"] != true)
        .filter(|s| {
            s["timestamp"]
                .as_str()
                .and_then(parse_local)
                .is_some_and(|t| now - t < chrono::TimeDelta::hours(3))
        })
        .filter_map(|s| {
            let (slat, slon) = (s["position"]["latitude"].as_f64()?, s["position"]["longitude"].as_f64()?);
            Some((haversine_km(lat, lon, slat, slon), s))
        })
        .filter(|(d, _)| *d <= max_km)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(d, s)| {
            let mut s = s.clone();
            s["distance_km"] = json!(d);
            s
        })
}

/// Série histórica agregada: `[{ ts, temp_media, sens_termica, umid_rel, pres_atmos,
/// vento_vel_med, vento_vel_max, vento_dir, chuva_mm, rio_nivel, radiacao }, ...]`, em ordem cronológica.
pub async fn historic(code: &str, hours: u64) -> Result<Vec<Value>, String> {
    let now = chrono::Local::now();
    let start = now - chrono::TimeDelta::hours(hours as i64);
    // Mesmas agregações que o site usa para cada período.
    let interval = match hours {
        0..=48 => "HOUR_1",
        49..=72 => "HOUR_3",
        _ => "HOUR_6",
    };
    let data = post(
        "Historic",
        HISTORIC_QUERY,
        json!({
            "stationCode": code,
            "startDate": start.format("%Y-%m-%d %H:%M:%S").to_string(),
            "endDate": now.format("%Y-%m-%d %H:%M:%S").to_string(),
            "interval": interval,
        }),
    )
    .await?;
    let items = data["historic"]["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        return Err(format!("a estação {code} não tem dados no período"));
    }
    Ok(items)
}
