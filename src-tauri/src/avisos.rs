//! Avisos do rio (subida rápida e falta de leitura), iguais no PC e no celular, e a verificação
//! em segundo plano do Android, chamada pelo Kotlin (`AlertWork.kt`) mesmo com o app fechado.

use crate::{alerts, config::RiverCfg};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Janela da subida do rio.
const RISE_MS: i64 = 6 * 3_600_000;
const RISE_SLACK_MS: i64 = 3_600_000;
/// Leitura mais velha que isso: o app avisa que ficou sem dados.
const STALE_MS: i64 = 6 * 3_600_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    /// Mesma chave = a notificação nova substitui a anterior (Android).
    pub key: String,
    /// "alertas" e "rio" tocam som; "info" é silenciosa.
    pub channel: String,
    pub title: String,
    pub body: String,
}

/// O que já foi avisado sobre o rio. Guardado em disco para não repetir a cada início.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct RiverState {
    code: String,
    last_at: Option<i64>,
    /// Nível no último aviso de subida; `None` = o rio não está em subida rápida.
    warned_cm: Option<f64>,
    stale: bool,
}

pub fn meters(cm: f64) -> String {
    format!("{:.2} m", cm / 100.0).replace('.', ",")
}

/// Última leitura e quanto o rio variou em 6 h (`None` se falta a leitura de 6 h antes).
fn trend(readings: &[(String, f64)]) -> Option<(i64, f64, Option<f64>)> {
    let times: Vec<(i64, f64)> = readings.iter().filter_map(|(t, v)| Some((alerts::reading_ms(t)?, *v))).collect();
    let &(at, cm) = times.last()?;
    let before = times
        .iter()
        .map(|(t, v)| ((t - (at - RISE_MS)).abs(), *v))
        .filter(|(d, _)| *d <= RISE_SLACK_MS)
        .min_by_key(|(d, _)| *d);
    Some((at, cm, before.map(|(_, v)| cm - v)))
}

fn river_notices(s: &mut RiverState, r: &RiverCfg, rise_cm: f64, readings: &[(String, f64)], now: i64) -> Vec<Notice> {
    let mut out = vec![];
    if s.code != r.code {
        *s = RiverState { code: r.code.clone(), ..Default::default() };
    }
    let name = if r.river.is_empty() { &r.name } else { &r.river };
    let last = trend(readings);
    if let Some((at, ..)) = last {
        s.last_at = Some(at);
    }
    let Some(at) = s.last_at else { return out };
    if now - at > STALE_MS {
        if !s.stale {
            s.stale = true;
            out.push(Notice {
                key: "rio-sem-leitura".into(),
                channel: "info".into(),
                title: format!("{name}: sem leitura nova"),
                body: format!(
                    "A última é de {} (estação {}). Enquanto isso, o Fluvia não consegue avisar se o rio subir.",
                    alerts::when(at), r.name
                ),
            });
        }
        return out;
    }
    s.stale = false;
    let Some((_, cm, Some(delta))) = last else { return out };
    if delta < rise_cm / 2.0 {
        s.warned_cm = None;
    } else if delta >= rise_cm && s.warned_cm.is_none_or(|w| cm >= w + rise_cm) {
        // Subida longa: avisa de novo só depois de subir outro tanto.
        s.warned_cm = Some(cm);
        out.push(Notice {
            key: "rio-subida".into(),
            channel: "rio".into(),
            title: format!("{name} subiu {delta:.0} cm em 6 h"),
            body: format!(
                "Nível de {} em {} (estação {}). Acompanhe a Defesa Civil. Emergência: 199 ou 193.",
                meters(cm), alerts::when(at), r.name
            ),
        });
    }
    out
}

/// Avisos do rio para estas leituras (vazio = a busca falhou). `rise_cm` vem do config.
pub fn river(dir: &Path, r: &RiverCfg, rise_cm: Option<f64>, readings: &[(String, f64)], now: i64) -> Vec<Notice> {
    let Some(rise_cm) = rise_cm.filter(|c| *c > 0.0) else { return vec![] };
    let file = dir.join("rio_avisos.json");
    let mut state = read(&file);
    let out = river_notices(&mut state, r, rise_cm, readings, now);
    write(&file, &state);
    out
}

fn read<T: for<'a> Deserialize<'a> + Default>(file: &Path) -> T {
    fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write(file: &Path, data: &impl Serialize) {
    let text = serde_json::to_string(data).unwrap_or_default();
    if let Err(e) = fs::write(file, text) {
        eprintln!("{}: {e}", file.display());
    }
}

#[cfg(any(mobile, test))]
pub use background::*;

#[cfg(any(mobile, test))]
mod background {
    use super::*;
    use crate::{
        alerts::{Alert, Source},
        config::{Config, Location},
        geo::{self, Municipality},
        river,
    };
    use serde_json::json;
    #[cfg(mobile)]
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::async_runtime::Mutex;

    const MIN: i64 = 60_000;
    /// O INMET manda ~770 KB por consulta: mais espaçado nos dados móveis.
    const INMET_WIFI_MS: i64 = 55 * MIN;
    const INMET_METERED_MS: i64 = 175 * MIN;
    /// A lista da Defesa Civil tem ~20 MB: só no Wi-Fi, e o app e o segundo plano dividem o resultado.
    const CIVIL_MS: i64 = 175 * MIN;
    const CIVIL_RETRY_MS: i64 = 25 * MIN;
    const ONLY_WIFI: &str = "Os alertas da Defesa Civil só são consultados no Wi-Fi.";

    /// Rede sem limite de dados? O Kotlin mantém isto atualizado para o Painel.
    #[cfg(mobile)]
    static UNMETERED: AtomicBool = AtomicBool::new(false);
    /// O app aberto e o segundo plano usam os mesmos arquivos: um de cada vez.
    static LOCK: Mutex<()> = Mutex::const_new(());

    #[derive(Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Saved {
        lat: f64,
        lon: f64,
        place: Option<Municipality>,
        /// Fora do Brasil: não há município para consultar.
        abroad: bool,
        inmet: Source,
        cemaden: Source,
        civil: Source,
        civil_tried: i64,
        /// Última verificação completa, para mostrar nas Configurações.
        checked_at: Option<i64>,
    }

    const SAVED: &str = "segundo_plano.json";
    const PENDING: &str = "avisos_pendentes.json";
    #[cfg(mobile)]
    pub const TEST_FLAG: &str = "testar_aviso";

    /// Outro local: os alertas guardados não valem mais.
    fn load(dir: &Path, loc: &Location) -> Saved {
        let s: Saved = read(&dir.join(SAVED));
        if river::haversine_km(s.lat, s.lon, loc.lat, loc.lon) < 1.0 {
            return s;
        }
        Saved { lat: loc.lat, lon: loc.lon, checked_at: s.checked_at, ..Default::default() }
    }

    fn due(s: &Source, every: i64, now: i64) -> bool {
        s.ok_at.is_none_or(|t| now - t >= every || t > now)
    }

    /// Alguma das consultas feitas deu certo? Sem nenhuma a fazer, também vale.
    pub(super) fn checked(tried: &[Option<bool>]) -> bool {
        tried.iter().flatten().any(|ok| *ok) || tried.iter().all(Option::is_none)
    }

    async fn update_civil(s: &mut Saved, place: &Municipality, loc: &Location, unmetered: bool, now: i64) {
        if !due(&s.civil, CIVIL_MS, now) {
            return;
        }
        if !unmetered {
            s.civil.update(Err(ONLY_WIFI.into()), now);
        } else if now - s.civil_tried >= CIVIL_RETRY_MS || s.civil_tried > now {
            s.civil_tried = now;
            s.civil.update(alerts::fetch_civil(place, loc.lat, loc.lon).await, now);
        }
    }

    /// Defesa Civil para o Painel do celular: usa o que o segundo plano já baixou.
    #[cfg(mobile)]
    pub async fn civil(dir: &Path, place: &Municipality, loc: &Location) -> Source {
        let _one = LOCK.lock().await;
        let now = chrono::Utc::now().timestamp_millis();
        let mut s = load(dir, loc);
        update_civil(&mut s, place, loc, UNMETERED.load(Ordering::Relaxed), now).await;
        write(&dir.join(SAVED), &s);
        s.civil
    }

    #[cfg(mobile)]
    pub fn checked_at(dir: &Path) -> Option<i64> {
        read::<Saved>(&dir.join(SAVED)).checked_at
    }

    pub(super) fn alert_notices(fresh: &[Alert], place: &str) -> Vec<Notice> {
        let single = if fresh.len() > 3 { 2 } else { fresh.len() };
        let mut out: Vec<Notice> = fresh[..single]
            .iter()
            .map(|a| {
                let (title, body) = alerts::notification(a, place);
                Notice { key: a.key.clone(), channel: if a.source == "ANA" { "rio" } else { "alertas" }.into(), title, body }
            })
            .collect();
        if fresh.len() > single {
            out.push(Notice {
                key: "mais-alertas".into(),
                channel: "alertas".into(),
                title: format!("Mais {} alertas para {place}", fresh.len() - single),
                body: "Abra o Fluvia para ver todos.".into(),
            });
        }
        out
    }

    /// Consulta as fontes e devolve `{ notices, status }`. `status` é a notificação fixa do nível.
    async fn check(dir: &Path, unmetered: bool) -> serde_json::Value {
        let _one = LOCK.lock().await;
        // Avisos que o Kotlin ainda não mostrou: ele apaga este arquivo depois de mostrar.
        let pending = dir.join(PENDING);
        let mut notices: Vec<Notice> = read(&pending);
        let Some(cfg) = fs::read_to_string(dir.join("config.json")).ok().and_then(|t| serde_json::from_str::<Config>(&t).ok())
        else {
            return json!({ "notices": notices, "status": null });
        };
        let loc = &cfg.location;
        let now = chrono::Utc::now().timestamp_millis();
        let mut s = load(dir, loc);
        let wants_alerts = cfg.alerts_enabled && cfg.alerts_notify_level > 0;

        if wants_alerts && s.place.is_none() && !s.abroad {
            match geo::municipality(loc.lat, loc.lon).await {
                Ok(Some(m)) => s.place = Some(m),
                Ok(None) => s.abroad = true,
                Err(e) => eprintln!("alertas: {e}"),
            }
        }
        let place = s.place.clone().filter(|_| wants_alerts);
        let inmet_due = due(&s.inmet, if unmetered { INMET_WIFI_MS } else { INMET_METERED_MS }, now);
        let (inmet, cemaden, levels) = tokio::join!(
            async {
                match &place {
                    Some(m) if inmet_due => Some(alerts::fetch_inmet(&m.ibge).await),
                    _ => None,
                }
            },
            async {
                match &place {
                    Some(m) => Some(alerts::fetch_cemaden(&m.ibge).await),
                    None => None,
                }
            },
            async {
                match &cfg.river {
                    Some(r) if wants_alerts || cfg.river_rise_cm.is_some() || cfg.river_status => Some(river::fetch_levels(&r.code, 48).await),
                    _ => None,
                }
            },
        );
        // Nenhuma consulta feita deu certo (ex.: sem internet): não conta como verificado.
        let tried = [
            inmet.as_ref().map(|r| r.is_ok()),
            cemaden.as_ref().map(|r| r.is_ok()),
            levels.as_ref().map(|r| r.is_ok()),
            (wants_alerts && place.is_none() && !s.abroad).then_some(false),
        ];
        let ok = checked(&tried);
        let levels = levels.and_then(Result::ok).unwrap_or_default();
        if let Some(r) = inmet {
            s.inmet.update(r, now);
        }
        if let Some(r) = cemaden {
            s.cemaden.update(r, now);
        }
        // Antes da Defesa Civil, que demora: se o Android interromper, o resto já ficou guardado.
        write(&dir.join(SAVED), &s);
        if let Some(m) = &place {
            if cfg.alerts_civil_defense {
                update_civil(&mut s, m, loc, unmetered, now).await;
            }
        }

        if wants_alerts {
            let file = dir.join("avisos_enviados.json");
            let mut records: alerts::Records = read(&file);
            let over = cfg.river.as_ref().filter(|_| !levels.is_empty()).and_then(|r| {
                alerts::river_level(&mut records, &json!({ "code": r.code, "readings": levels }), r, now)
            });
            let civil: &[Alert] = if cfg.alerts_civil_defense { &s.civil.items } else { &[] };
            let items = alerts::merge(&[civil, &s.inmet.items, &s.cemaden.items, over.as_slice()], now);
            let fresh = alerts::to_notify(&mut records, &items, cfg.alerts_notify_level, now);
            // Antes do registro: se o Android encerrar o app aqui, repete em vez de perder o aviso.
            notices.extend(alert_notices(&fresh, &loc.name));
            write(&pending, &notices);
            write(&file, &records);
        }
        let mut status = None;
        if let Some(r) = &cfg.river {
            notices.extend(super::river(dir, r, cfg.river_rise_cm, &levels, now));
            write(&pending, &notices);
            if cfg.river_status {
                status = trend(&levels).map(|(at, cm, delta)| {
                    let name = if r.river.is_empty() { &r.name } else { &r.river };
                    let change = match delta.map(|d| d.round() as i64) {
                        Some(d) if d >= 2 => format!("Subindo {d} cm em 6 h. "),
                        Some(d) if d <= -2 => format!("Descendo {} cm em 6 h. ", -d),
                        Some(_) => "Estável nas últimas 6 h. ".into(),
                        None => String::new(),
                    };
                    json!({ "title": format!("{name}: {}", meters(cm)), "body": format!("{change}Leitura de {}.", alerts::when(at)) })
                });
            }
        }
        if ok {
            s.checked_at = Some(now);
        }
        write(&dir.join(SAVED), &s);
        // Busca do nível falhou: `keep` deixa na tela o último, que mostra a própria hora.
        json!({ "notices": notices, "status": status, "keep": cfg.river_status, "ok": ok })
    }

    pub fn run(dir: &Path, unmetered: bool) -> String {
        match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt.block_on(check(dir, unmetered)).to_string(),
            Err(e) => {
                eprintln!("segundo plano: {e}");
                "{}".into()
            }
        }
    }

    #[cfg(mobile)]
    pub fn set_unmetered(on: bool) {
        UNMETERED.store(on, Ordering::Relaxed);
    }
}

/// Pontes para o Kotlin (`Background.kt`). Não dependem da tela do app.
#[cfg(target_os = "android")]
mod bridge {
    use jni::{
        objects::{JClass, JString},
        sys::{jboolean, jstring},
        JNIEnv,
    };

    #[no_mangle]
    pub extern "system" fn Java_com_appclima_desktop_Background_check(
        mut env: JNIEnv, _: JClass, dir: JString, unmetered: jboolean,
    ) -> jstring {
        let Ok(dir) = env.get_string(&dir).map(String::from) else { return std::ptr::null_mut() };
        let out = super::run(std::path::Path::new(&dir), unmetered != 0);
        env.new_string(out).map_or(std::ptr::null_mut(), |s| s.into_raw())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_appclima_desktop_Background_setUnmetered(_: JNIEnv, _: JClass, on: jboolean) {
        super::set_unmetered(on != 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3_600_000;
    /// 26/12/2026 00:00 em Brasília.
    const T0: i64 = 1_798_254_000_000;

    fn cfg() -> RiverCfg {
        RiverCfg { code: "1".into(), name: "Centro".into(), river: "Rio Teste".into(), ..Default::default() }
    }

    /// Uma leitura por hora, começando em T0.
    fn series(cm: &[f64]) -> Vec<(String, f64)> {
        cm.iter().enumerate().map(|(h, v)| (format!("2026-12-26T{h:02}:00:00"), *v)).collect()
    }

    #[test]
    fn subida_avisa_uma_vez_e_de_novo_so_se_subir_outro_tanto() {
        let mut s = RiverState::default();
        let mut run = |cm: &[f64]| river_notices(&mut s, &cfg(), 30.0, &series(cm), T0 + cm.len() as i64 * H).len();
        let mut cm = vec![100.0, 100.0, 105.0, 110.0, 115.0, 120.0, 125.0];
        assert_eq!(run(&cm), 0, "25 cm em 6 h ainda não avisa");
        cm.push(132.0);
        assert_eq!(run(&cm), 1);
        assert_eq!(run(&cm), 0, "mesma leitura não repete");
        cm.push(150.0);
        assert_eq!(run(&cm), 0, "subiu só 18 cm desde o aviso");
        cm.push(163.0);
        assert_eq!(run(&cm), 1);
        cm.extend([163.0; 7]);
        assert_eq!(run(&cm), 0, "estável: volta ao começo");
        cm.push(195.0);
        assert_eq!(run(&cm), 1, "nova subida");
    }

    #[test]
    fn texto_da_subida() {
        let r = series(&[914.0, 0.0, 0.0, 0.0, 0.0, 0.0, 972.0]);
        let n = river_notices(&mut RiverState::default(), &cfg(), 30.0, &r, T0 + 7 * H);
        assert_eq!(n[0].title, "Rio Teste subiu 58 cm em 6 h");
        assert!(n[0].body.starts_with("Nível de 9,72 m em 26/12 06:00 (estação Centro)."), "{}", n[0].body);
    }

    #[test]
    fn sem_leitura_avisa_uma_vez_mesmo_com_a_busca_falhando() {
        let mut s = RiverState::default();
        let r = series(&[100.0; 7]);
        assert!(river_notices(&mut s, &cfg(), 30.0, &r, T0 + 8 * H).is_empty());
        assert_eq!(river_notices(&mut s, &cfg(), 30.0, &[], T0 + 13 * H)[0].key, "rio-sem-leitura");
        assert!(river_notices(&mut s, &cfg(), 30.0, &r, T0 + 14 * H).is_empty());
        // Leitura velha com subida forte não vira aviso de subida.
        let old = series(&[100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 200.0]);
        assert!(river_notices(&mut s, &cfg(), 30.0, &old, T0 + 14 * H).is_empty());
    }

    #[test]
    fn so_conta_como_verificado_se_alguma_fonte_respondeu() {
        assert!(!checked(&[Some(false), Some(false), None]));
        assert!(checked(&[Some(false), Some(true)]));
        assert!(checked(&[None, None]));
    }

    #[test]
    fn falta_a_leitura_de_6h_antes() {
        let r = series(&[100.0, 180.0]);
        assert!(river_notices(&mut RiverState::default(), &cfg(), 30.0, &r, T0 + 2 * H).is_empty());
    }

    /// Consulta as fontes de verdade: `cargo test --lib -- --ignored --nocapture verificacao`.
    #[test]
    #[ignore = "usa a internet"]
    fn verificacao_completa() {
        let dir = std::env::temp_dir().join("fluvia-avisos-teste");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut c = crate::config::Config { alerts_notify_level: 1, river_status: true, alerts_civil_defense: false, ..Default::default() };
        c.river = Some(RiverCfg { code: "87450020".into(), name: "Usina do Gasômetro".into(), river: "Rio Guaíba".into(), ..Default::default() });
        fs::write(dir.join("config.json"), serde_json::to_string(&c).unwrap()).unwrap();
        println!("1ª: {}", run(&dir, true));
        let _ = fs::remove_file(dir.join("avisos_pendentes.json"));
        println!("2ª: {}", run(&dir, true));
    }
}
