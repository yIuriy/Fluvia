//! Rede Hidrometeorológica da Defesa Civil do RS (~130 estações automáticas, dados a cada 5 min).
//! API GraphQL pública que só aceita o texto EXATO das consultas `Tags_data` e `Historic`
//! (copiadas do site redehidrometeorologica.defesacivil.rs.gov.br para `defesacivil/*.graphql`).
//! Se o site mudar o texto das consultas, a API passa a recusar as nossas: atualize os arquivos.
//!
//! Unidades (as mesmas que o site mostra): temperatura °C, umidade %, pressão hPa,
//! vento km/h, chuva mm, radiação W/m², nível do rio em metros de cota (altitude da água).

use crate::{net, river::haversine_km};
use serde_json::{json, Value};
use std::time::Duration;

const API: &str = "https://redehidrometeorologica.defesacivil.rs.gov.br/graphql";
const SOURCE: &str = "a Defesa Civil RS";
const TAGS_QUERY: &str = include_str!("defesacivil/tags.graphql");
const HISTORIC_QUERY: &str = include_str!("defesacivil/historic.graphql");

async fn post(operation: &str, query: &str, variables: Value) -> Result<Value, String> {
    let client = net::client(40);
    let payload = json!({ "operationName": operation, "query": query, "variables": variables });
    let send = || async { client.post(API).json(&payload).send().await };
    // A API responde 400 com um JSON explicando o erro, então o corpo é lido mesmo sem 2xx.
    let mut resp = send().await.map_err(|e| net::friendly(SOURCE, &e))?;
    if resp.status().is_server_error() {
        eprintln!("[{SOURCE}] HTTP {}; tentando de novo", resp.status());
        tokio::time::sleep(Duration::from_secs(3)).await;
        resp = send().await.map_err(|e| net::friendly(SOURCE, &e))?;
        if resp.status().is_server_error() {
            return Err(format!("A Defesa Civil RS está fora do ar ou instável agora (erro {}).", resp.status().as_u16()));
        }
    }
    let body: Value = resp.json().await.map_err(|e| net::friendly(SOURCE, &e))?;
    if let Some(err) = body["errors"].get(0) {
        eprintln!("[{SOURCE}] {err}");
        return Err(match err["extensions"]["code"].as_str() {
            Some("QUERY_NOT_ALLOWED") => {
                "A Defesa Civil RS mudou a forma de consultar os dados. O app precisa ser atualizado.".into()
            }
            _ => "A Defesa Civil RS não aceitou a consulta agora.".into(),
        });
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
        return Err(format!("A estação {code} da Defesa Civil RS não tem dados no período."));
    }
    Ok(items)
}
