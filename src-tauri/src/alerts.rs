//! Alertas de tempo severo e de cheia para o município do usuário.
//! Fontes: avisos do INMET e alertas do CEMADEN (as duas informam o código IBGE dos municípios),
//! alertas da Defesa Civil (IDAP: a lista nacional tem ~20 MB por consulta) e as cotas do rio que o usuário preencheu. São APIs públicas dos próprios sites, sem contrato:
//! resposta fora do formato vira erro, nunca "sem alertas".

use crate::net;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

const INMET_URL: &str = "https://apiprevmet3.inmet.gov.br/avisos/ativos";
const INMET: &str = "o INMET";
const CEMADEN_URL: &str = "https://painelalertas.cemaden.gov.br/wsAlertas2";
const CEMADEN: &str = "o CEMADEN";

const CIVIL_URL: &str = "https://idapfile.mdr.gov.br/idap/api/rss/cap";
const CIVIL: &str = "a Defesa Civil";

/// Horas do INMET e da ANA são de Brasília (UTC-3, sem horário de verão).
const BRT_SECS: i32 = 3 * 3600;
/// Quanto o rio precisa baixar da cota para o alerta sair: evita ligar e desligar na borda.
const RIVER_MARGIN_CM: f64 = 5.0;
/// Leitura do rio mais velha que isso não gera alerta.
const RIVER_FRESH_MS: i64 = 6 * 3_600_000;
/// Fonte fora do ar: os alertas já obtidos continuam valendo por este tempo.
const KEEP_MS: i64 = 6 * 3_600_000;
/// Registro de alerta que sumiu das fontes é apagado depois deste tempo.
const FORGET_MS: i64 = 48 * 3_600_000;

/// Gravidade comum às fontes: 1 = atenção, 2 = perigo, 3 = grande perigo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    /// Identifica o alerta entre atualizações (para não notificar de novo).
    pub key: String,
    pub source: String,
    pub event: String,
    pub level: u8,
    /// Nome da gravidade como a fonte usa ("Perigo Potencial", "Muito Alto"...).
    pub level_name: String,
    /// Início e fim em ms Unix. O CEMADEN não informa fim: vale enquanto estiver na lista.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub description: String,
    pub advice: Vec<String>,
}

/// Situação de uma fonte: últimos alertas obtidos e o erro da última tentativa, se houve.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub items: Vec<Alert>,
    pub error: Option<String>,
    pub ok_at: Option<i64>,
}

impl Source {
    pub fn update(&mut self, result: Result<Vec<Alert>, String>, now: i64) {
        match result {
            Ok(items) => *self = Self { items, error: None, ok_at: Some(now) },
            Err(e) => {
                self.error = Some(e);
                if self.ok_at.is_none_or(|t| now - t > KEEP_MS) {
                    self.items.clear();
                }
            }
        }
    }
}

async fn get_json(source: &str, url: &str) -> Result<Value, String> {
    let client = net::client(30);
    net::send(source, || client.get(url))
        .await?
        .json()
        .await
        .map_err(|e| net::friendly(source, &e))
}

pub async fn fetch_inmet(ibge: &str) -> Result<Vec<Alert>, String> {
    let body = get_json(INMET, INMET_URL).await?;
    parse_inmet(&body, ibge).ok_or_else(|| net::unexpected(INMET, "sem as listas hoje/futuro"))
}

pub async fn fetch_cemaden(ibge: &str) -> Result<Vec<Alert>, String> {
    let body = get_json(CEMADEN, CEMADEN_URL).await?;
    parse_cemaden(&body, ibge).ok_or_else(|| net::unexpected(CEMADEN, "sem a lista alertas"))
}

/// Alertas da Defesa Civil que valem para o ponto ou para o município dele.
pub async fn fetch_civil(place: &crate::geo::Municipality, lat: f64, lon: f64) -> Result<Vec<Alert>, String> {
    // A lista é grande e o servidor é lento: ~13 s numa conexão boa.
    let client = net::client(120);
    let xml = net::send(CIVIL, || client.get(CIVIL_URL))
        .await?
        .text()
        .await
        .map_err(|e| net::friendly(CIVIL, &e))?;
    parse_civil(&xml, place, lat, lon).map_err(|e| net::unexpected(CIVIL, e))
}

/// Minúsculas, sem acento nem pontuação: "Sant'Ana do Livramento" = "Santana do Livramento".
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// A área cita o município? Formato: "Pelotas/RS, Canguçu/RS". Nome todo em maiúsculas é o
/// estado ("SÃO PAULO/SP"), e aí só o polígono diz se o ponto está dentro.
fn names_city(area: &str, place: &crate::geo::Municipality) -> bool {
    area.split(',').filter_map(|p| p.trim().rsplit_once('/')).any(|(name, uf)| {
        name != name.to_uppercase() && uf == place.uf && plain(name) == plain(&place.name)
    })
}

/// Ponto dentro do polígono CAP ("lat,lon lat,lon ...").
fn inside(polygon: &str, lat: f64, lon: f64) -> bool {
    let pts: Vec<(f64, f64)> = polygon
        .split_whitespace()
        .filter_map(|p| p.split_once(','))
        .filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .collect();
    let mut hit = false;
    for i in 0..pts.len() {
        let ((ya, xa), (yb, xb)) = (pts[i], pts[(i + pts.len() - 1) % pts.len()]);
        if (ya > lat) != (yb > lat) && lon < (xb - xa) * (lat - ya) / (yb - ya) + xa {
            hit = !hit;
        }
    }
    hit
}

fn parse_civil(xml: &str, place: &crate::geo::Municipality, lat: f64, lon: f64) -> Result<Vec<Alert>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    if doc.root_element().tag_name().name() != "feed" {
        return Err("não é a lista de alertas".into());
    }
    let mut found: Vec<(i64, String, Alert)> = vec![];
    for alert in doc.descendants().filter(|n| n.tag_name().name() == "alert") {
        let texts = |tag: &'static str| {
            alert.descendants().filter(move |n| n.tag_name().name() == tag).filter_map(|n| n.text()).map(str::trim)
        };
        let text = |tag| texts(tag).next().unwrap_or_default();
        // Fora testes, exercícios e cancelamentos.
        if text("status") != "Actual" || text("msgType") == "Cancel" {
            continue;
        }
        if !texts("areaDesc").any(|a| names_city(a, place)) && !texts("polygon").any(|p| inside(p, lat, lon)) {
            continue;
        }
        let time = |tag| chrono::DateTime::parse_from_rfc3339(text(tag)).ok().map(|t| t.timestamp_millis());
        let (level, level_name) = match text("severity") {
            "Extreme" => (3, "Extremo"),
            "Moderate" | "Minor" => (1, "Moderado"),
            _ => (2, "Severo"),
        };
        let event = text("event").trim_start_matches("TEMPESTADE LOCAL/CONVECTIVA - ").to_lowercase();
        let mut chars = event.chars();
        let event = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_else(|| "Alerta".to_string());
        found.push((
            time("sent").unwrap_or(0),
            text("areaDesc").to_string(),
            Alert {
                key: format!("defesacivil:{}", text("identifier")),
                source: "Defesa Civil".into(),
                event,
                level,
                level_name: level_name.to_string(),
                start: time("onset"),
                end: time("expires"),
                description: text("description").to_string(),
                advice: texts("instruction").filter(|s| !s.is_empty()).map(str::to_string).collect(),
            },
        ));
    }
    // Alerta reemitido (ex.: de laranja para vermelho): fica só o mais novo, a não ser que o
    // antigo, ainda válido, seja mais grave.
    let replaced = |(sent, area, a): &(i64, String, Alert)| {
        found.iter().any(|(s, ar, b)| s > sent && ar == area && b.event == a.event && b.level >= a.level)
    };
    Ok(found.iter().filter(|f| !replaced(f)).map(|(_, _, a)| a.clone()).collect())
}

fn brasilia_ms(s: &str) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok()?;
    Some((t.and_utc().timestamp() + i64::from(BRT_SECS)) * 1000)
}

fn text_list(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect()
}

/// `None` = resposta fora do formato esperado.
fn parse_inmet(body: &Value, ibge: &str) -> Option<Vec<Alert>> {
    let (today, future) = (body["hoje"].as_array()?, body["futuro"].as_array()?);
    let mut out: Vec<Alert> = vec![];
    for a in today.iter().chain(future) {
        if a["encerrado"] == true {
            continue;
        }
        if !a["geocodes"].as_str()?.split(',').any(|c| c.trim() == ibge) {
            continue;
        }
        let level_name = a["severidade"].as_str().unwrap_or("Aviso").to_string();
        let alert = Alert {
            key: format!("inmet:{}", a["id_aviso"]),
            source: "INMET".into(),
            event: a["descricao"].as_str().unwrap_or("Aviso meteorológico").to_string(),
            level: match level_name.as_str() {
                "Perigo Potencial" => 1,
                "Grande Perigo" => 3,
                // Nome desconhecido é tratado como perigo, por segurança.
                _ => 2,
            },
            level_name,
            // `data_inicio`/`data_fim` vêm sempre à meia-noite; a hora certa está em `inicio`/`fim`.
            start: a["inicio"].as_str().and_then(brasilia_ms),
            end: a["fim"].as_str().and_then(brasilia_ms),
            description: text_list(&a["riscos"]).join(" "),
            advice: text_list(&a["instrucoes"]),
        };
        // O mesmo aviso pode vir mais de uma vez na lista.
        if !out.iter().any(|o| o.key == alert.key) {
            out.push(alert);
        }
    }
    Some(out)
}

/// `None` = resposta fora do formato esperado.
fn parse_cemaden(body: &Value, ibge: &str) -> Option<Vec<Alert>> {
    let mut out = vec![];
    for a in body["alertas"].as_array()? {
        if a["codibge"].as_i64()?.to_string() != ibge {
            continue;
        }
        let raw = a["evento"].as_str().unwrap_or("Alerta");
        let level_name = a["nivel"].as_str().unwrap_or("Alto").to_string();
        let flood = raw.contains("Hidrol");
        let (event, description, advice) = if flood {
            (
                "Risco de inundação ou alagamento",
                "Possibilidade de inundação, enxurrada ou alagamento no município.",
                "Fique longe de margens e áreas alagáveis e não atravesse água em movimento, a pé ou de carro.",
            )
        } else if raw.contains("Massa") {
            (
                "Risco de deslizamento",
                "Possibilidade de deslizamento de terra em encostas do município.",
                "Em área de encosta, observe rachaduras, estalos e água barrenta. Se notar algo, saia do local.",
            )
        } else {
            (raw.split(" - ").next().unwrap_or(raw), "", "Siga as orientações da Defesa Civil.")
        };
        out.push(Alert {
            key: format!("cemaden:{}", a["cod_alerta"]),
            source: "CEMADEN".into(),
            event: event.to_string(),
            level: match level_name.as_str() {
                "Moderado" => 1,
                "Muito Alto" => 3,
                _ => 2,
            },
            level_name,
            start: None,
            end: None,
            description: description.to_string(),
            advice: vec![
                advice.to_string(),
                "Emergência: Defesa Civil 199, Bombeiros 193.".to_string(),
            ],
        });
    }
    Some(out)
}

/// Alerta pelas cotas que o usuário preencheu. `previous` é a gravidade da última verificação.
pub fn river_alert(river: &Value, cfg: &crate::config::RiverCfg, previous: u8, now: i64) -> Option<Alert> {
    if river["code"] != cfg.code.as_str() {
        return None;
    }
    let last = river["readings"].as_array()?.last()?;
    let cm = last[1].as_f64()?;
    let at = reading_ms(last[0].as_str()?)?;
    if now - at > RIVER_FRESH_MS {
        return None;
    }
    let above = |limit: Option<f64>, level: u8| {
        limit.is_some_and(|l| cm >= l - if previous >= level { RIVER_MARGIN_CM } else { 0.0 })
    };
    let (level, event, level_name) = if above(cfg.flood_cm, 3) {
        (3, "na cota de inundação", "Inundação")
    } else if above(cfg.alert_cm, 2) {
        (2, "na cota de alerta", "Alerta")
    } else {
        return None;
    };
    let name = if cfg.river.is_empty() { &cfg.name } else { &cfg.river };
    Some(Alert {
        key: format!("rio:{}", cfg.code),
        source: "ANA".into(),
        event: format!("{name} {event}"),
        level,
        level_name: level_name.to_string(),
        start: Some(at),
        end: None,
        description: format!("Nível de {} m na estação {}.", format!("{:.2}", cm / 100.0).replace('.', ","), cfg.name),
        advice: vec!["Emergência: Defesa Civil 199, Bombeiros 193.".to_string()],
    })
}

pub fn reading_ms(s: &str) -> Option<i64> {
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp_millis());
    }
    let t = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok()?;
    Some((t.and_utc().timestamp() + i64::from(BRT_SECS)) * 1000)
}

/// Alerta das cotas, com a gravidade anterior tirada do registro. Só com leituras em mãos: ao iniciar,
/// o nível ainda não chegou, e apagar o registro repetiria a notificação a cada início do app.
pub fn river_level(records: &mut Records, river: &Value, cfg: &crate::config::RiverCfg, now: i64) -> Option<Alert> {
    if !river["readings"].is_array() {
        return None;
    }
    let key = format!("rio:{}", cfg.code);
    let alert = river_alert(river, cfg, records.get(&key).map_or(0, |x| x.level), now);
    if alert.is_none() {
        records.remove(&key);
    }
    alert
}

/// Junta as fontes: tira os vencidos e põe os mais graves (e depois os mais próximos) primeiro.
pub fn merge(lists: &[&[Alert]], now: i64) -> Vec<Alert> {
    let mut all: Vec<Alert> = lists
        .iter()
        .flat_map(|l| l.iter())
        .filter(|a| a.end.is_none_or(|e| e > now))
        .cloned()
        .collect();
    all.sort_by_key(|a| (std::cmp::Reverse(a.level), a.start.unwrap_or(0)));
    all
}

// ---------- O que já foi notificado ----------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Record {
    /// Gravidade na última verificação.
    pub level: u8,
    /// Gravidade já notificada (0 = nenhuma).
    notified: u8,
    seen: i64,
}

/// Guardado em disco: sem isso, cada início do Windows repetiria todas as notificações.
pub type Records = HashMap<String, Record>;

/// Alertas que merecem notificação agora: novos a partir de `min_level`, ou que pioraram.
/// `min_level` 0 = não notificar.
pub fn to_notify(records: &mut Records, alerts: &[Alert], min_level: u8, now: i64) -> Vec<Alert> {
    let mut out = vec![];
    for a in alerts {
        let r = records.entry(a.key.clone()).or_default();
        (r.level, r.seen) = (a.level, now);
        r.notified = r.notified.min(a.level);
        if min_level > 0 && a.level >= min_level && a.level > r.notified {
            r.notified = a.level;
            out.push(a.clone());
        }
    }
    records.retain(|_, r| now - r.seen < FORGET_MS);
    out
}

/// Dia e hora de Brasília.
pub fn when(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms - i64::from(BRT_SECS) * 1000)
        .map(|t| t.format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

/// Título e texto da notificação.
pub fn notification(a: &Alert, place: &str) -> (String, String) {
    let period = match (a.start, a.end) {
        (Some(s), Some(e)) => format!(", {} a {}", when(s), when(e)),
        _ => String::new(),
    };
    (
        format!("{}: {}", a.level_name, a.event),
        format!("{place}{period} ({}). {}", a.source, a.description),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RiverCfg;
    use serde_json::json;

    fn inmet(id: i64, sev: &str, geocodes: &str, encerrado: bool) -> Value {
        json!({
            "id_aviso": id, "severidade": sev, "descricao": "Tempestade", "geocodes": geocodes,
            "data_inicio": "2026-12-27T00:00:00.000Z", "inicio": "2026-12-27 11:00", "fim": "2026-12-27 23:59",
            "encerrado": encerrado, "riscos": ["Chuva  forte."], "instrucoes": ["Abrigue-se. ", ""],
        })
    }

    fn alert(key: &str, level: u8) -> Alert {
        Alert {
            key: key.into(), source: "INMET".into(), event: "Tempestade".into(), level, level_name: "Perigo".into(),
            start: None, end: None, description: String::new(), advice: vec![],
        }
    }

    #[test]
    fn inmet_filtra_municipio_encerrado_e_repetido() {
        let body = json!({
            "hoje": [inmet(1, "Perigo", "4314407,4304507", false), inmet(2, "Perigo", "43144071", false)],
            "futuro": [inmet(1, "Perigo", "4314407", false), inmet(3, "Grande Perigo", "4314407", true)],
        });
        let a = parse_inmet(&body, "4314407").unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].key.as_str(), a[0].level), ("inmet:1", 2));
        // 27/12/2026 11:00 em Brasília = 14:00 UTC.
        assert_eq!(a[0].start, Some(1_798_380_000_000));
        assert_eq!(a[0].description, "Chuva forte.");
        assert_eq!(a[0].advice, ["Abrigue-se."]);
    }

    #[test]
    fn formato_inesperado_nao_vira_sem_alertas() {
        assert!(parse_inmet(&json!({ "erro": "x" }), "4314407").is_none());
        assert!(parse_cemaden(&json!([]), "4314407").is_none());
        assert_eq!(parse_cemaden(&json!({ "alertas": [] }), "4314407"), Some(vec![]));
    }

    #[test]
    fn cemaden_por_codigo_e_nivel() {
        let body = json!({ "alertas": [
            { "cod_alerta": 7, "codibge": 4314407, "evento": "Risco Hidrológico - Muito Alto", "nivel": "Muito Alto" },
            { "cod_alerta": 8, "codibge": 4304507, "evento": "Movimentos de Massa - Moderado", "nivel": "Moderado" },
        ]});
        let a = parse_cemaden(&body, "4314407").unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].level, a[0].event.as_str()), (3, "Risco de inundação ou alagamento"));
    }

    #[test]
    fn defesa_civil_por_municipio_ou_poligono() {
        let item = |id: &str, sent: &str, sev: &str, event: &str, area: &str, poly: &str, status: &str| {
            format!(
                "<entry><content><alert xmlns='urn:oasis:names:tc:emergency:cap:1.2'><identifier>{id}</identifier>\
                 <sent>2026-12-26T{sent}:00-03:00</sent><status>{status}</status><msgType>Alert</msgType><info>\
                 <event>{event}</event><severity>{sev}</severity><onset>2026-12-26T{sent}:00-03:00</onset>\
                 <expires>2026-12-27T11:00:00-03:00</expires><description>D</description><instruction>I</instruction>\
                 <area><areaDesc>{area}</areaDesc><polygon>{poly}</polygon></area></info></alert></content></entry>"
            )
        };
        let far = "-10,-50 -10,-51 -11,-51 -11,-50";
        let near = "-31,-52 -31,-53 -32,-53 -32,-52";
        let storm = "TEMPESTADE LOCAL/CONVECTIVA - VENDAVAL";
        let xml = format!(
            "<feed xmlns='http://www.w3.org/2005/Atom'>{}</feed>",
            [
                item("1", "10:03", "Severe", "INUNDAÇÕES", "Canguçu/RS, Pelotas/RS", far, "Actual"),
                item("2", "13:45", "Extreme", "INUNDAÇÕES", "Canguçu/RS, Pelotas/RS", far, "Actual"),
                item("3", "12:00", "Severe", storm, "RIO GRANDE DO SUL/RS", near, "Actual"),
                item("4", "12:00", "Severe", storm, "RIO GRANDE DO SUL/RS", far, "Actual"),
                item("5", "12:00", "Severe", storm, "Pelotas/SC", far, "Actual"),
                item("6", "12:00", "Extreme", storm, "Pelotas/RS", near, "Exercise"),
            ]
            .concat()
        );
        let place = crate::geo::Municipality { ibge: "4314407".into(), name: "Pelotas".into(), uf: "RS".into() };
        let a = parse_civil(&xml, &place, -31.77, -52.34).unwrap();
        let got: Vec<_> = a.iter().map(|a| (a.key.as_str(), a.level, a.event.as_str())).collect();
        assert_eq!(got, [("defesacivil:2", 3, "Inundações"), ("defesacivil:3", 2, "Vendaval")]);
        assert_eq!(a[0].end, Some(1_798_380_000_000));
        assert!(parse_civil("<html/>", &place, 0.0, 0.0).is_err());
        assert!(parse_civil("fora do ar", &place, 0.0, 0.0).is_err());
    }

    #[test]
    fn nome_do_estado_nao_vale_como_municipio() {
        let place = |name: &str, uf: &str| crate::geo::Municipality { ibge: String::new(), name: name.into(), uf: uf.into() };
        assert!(!names_city("SÃO PAULO/SP", &place("São Paulo", "SP")));
        assert!(names_city("São Paulo/SP", &place("São Paulo", "SP")));
        assert!(names_city("Santana do Livramento/RS", &place("Sant'Ana do Livramento", "RS")));
    }

    #[test]
    fn merge_tira_vencidos_e_ordena_por_gravidade() {
        let mut old = alert("a", 3);
        old.end = Some(100);
        let out = merge(&[&[alert("b", 1), old], &[alert("c", 2)]], 200);
        assert_eq!(out.iter().map(|a| a.key.as_str()).collect::<Vec<_>>(), ["c", "b"]);
    }

    #[test]
    fn notifica_uma_vez_e_de_novo_se_piorar() {
        let mut r = Records::new();
        assert_eq!(to_notify(&mut r, &[alert("a", 1)], 2, 0).len(), 0, "abaixo do mínimo");
        assert_eq!(to_notify(&mut r, &[alert("a", 2)], 2, 1).len(), 1, "piorou");
        // Reinício do app: os registros vêm do disco.
        let mut r: Records = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(to_notify(&mut r, &[alert("a", 2)], 2, 2).len(), 0, "já avisado");
        assert_eq!(to_notify(&mut r, &[alert("a", 3)], 2, 3).len(), 1, "piorou de novo");
        assert_eq!(to_notify(&mut r, &[alert("a", 1)], 2, 4).len(), 0, "melhorou");
        assert_eq!(to_notify(&mut r, &[alert("a", 3)], 0, 5).len(), 0, "notificações desligadas");
        assert_eq!(to_notify(&mut r, &[alert("a", 3)], 2, 6).len(), 1, "voltou a piorar");
        to_notify(&mut r, &[], 2, 6 + FORGET_MS);
        assert!(r.is_empty(), "registro antigo é apagado");
    }

    #[test]
    fn rio_na_cota_com_margem() {
        let cfg = RiverCfg { code: "1".into(), name: "X".into(), river: "RIO X".into(), alert_cm: Some(700.0), flood_cm: Some(900.0) };
        let river = |cm: f64| json!({ "code": "1", "readings": [["2026-12-27T11:00:00", cm]] });
        let now = 1_798_380_000_000;
        let level = |cm, prev| river_alert(&river(cm), &cfg, prev, now).map(|a| a.level);
        assert_eq!(level(699.0, 0), None);
        assert_eq!(level(700.0, 0), Some(2));
        assert_eq!(level(696.0, 2), Some(2), "não sai logo abaixo da cota");
        assert_eq!(level(694.0, 2), None);
        assert_eq!(level(901.0, 2), Some(3));
        assert!(river_alert(&river(950.0), &cfg, 0, now + RIVER_FRESH_MS + 1).is_none(), "leitura velha");
        let sem_cota = RiverCfg { alert_cm: None, flood_cm: None, ..cfg.clone() };
        assert!(river_alert(&river(950.0), &sem_cota, 0, now).is_none());
    }

    #[test]
    fn falha_mantem_alertas_por_um_tempo() {
        let mut s = Source::default();
        s.update(Ok(vec![alert("a", 2)]), 0);
        s.update(Err("fora do ar".into()), 1000);
        assert_eq!((s.items.len(), s.error.is_some()), (1, true));
        s.update(Err("fora do ar".into()), KEEP_MS + 1);
        assert!(s.items.is_empty());
    }

    #[test]
    fn texto_da_notificacao() {
        let a = parse_inmet(&json!({ "hoje": [inmet(1, "Perigo", "1", false)], "futuro": [] }), "1").unwrap();
        let (title, body) = notification(&a[0], "Pelotas");
        assert_eq!(title, "Perigo: Tempestade");
        assert_eq!(body, "Pelotas, 27/12 11:00 a 27/12 23:59 (INMET). Chuva forte.");
    }
}
