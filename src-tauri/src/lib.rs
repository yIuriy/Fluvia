mod alerts;
mod avisos;
mod config;
mod defesacivil;
mod geo;
mod maps;
mod metar;
mod net;
mod river;
mod weather;

use config::{Config, Location, RiverCfg};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

// Só no PC: bandeja, widgets na área de trabalho, iniciar com o sistema.
#[cfg(desktop)]
use config::WidgetCfg;
#[cfg(desktop)]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    LogicalPosition, LogicalSize, WindowEvent,
};
#[cfg(desktop)]
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
#[cfg(desktop)]
use tauri_plugin_notification::NotificationExt;

#[cfg(desktop)]
const WIDGET_PREFIX: &str = "widget-";
/// Janela principal (abas Painel e Configurações). Só existe enquanto está aberta.
const MAIN_LABEL: &str = "main";
/// Intervalo entre detecções automáticas de localização.
const LOCATE_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Só troca de local se a nova posição estiver a mais disso da atual (evita oscilação).
const LOCATE_MIN_KM: f64 = 5.0;
/// Distância máxima para escolher uma estação de nível automaticamente.
const STATION_MAX_KM: f64 = 100.0;

/// Intervalo da verificação de alertas (não segue `refresh_minutes`, que pode ser de horas).
const ALERTS_EVERY: Duration = Duration::from_secs(30 * 60);
/// Depois de uma falha, verifica de novo mais cedo.
const ALERTS_RETRY: Duration = Duration::from_secs(5 * 60);

/// A lista da Defesa Civil é grande: não baixa de novo antes disso (salvo pedido do usuário).
#[cfg(desktop)]
const CIVIL_EVERY_MS: i64 = 25 * 60_000;
#[cfg(desktop)]
const CIVIL_MANUAL_MS: i64 = 5 * 60_000;

/// Município e fontes da última verificação de alertas.
#[derive(Default)]
struct AlertState {
    /// Local já resolvido e o município dele (`None` = fora do Brasil).
    place: Option<(Location, Option<geo::Municipality>)>,
    /// Falha ao descobrir o município: sem ele não dá para verificar nada.
    place_error: Option<String>,
    inmet: alerts::Source,
    cemaden: alerts::Source,
    civil: alerts::Source,
    records: alerts::Records,
    latest: Option<Value>,
}

struct AppState {
    config: Mutex<Config>,
    weather: Mutex<Option<Value>>,
    river: Mutex<Option<Value>>,
    radar: Mutex<Option<Value>>,
    last_locate: Mutex<Option<Instant>>,
    /// Aeroporto (METAR) e estação de chuva escolhidos para o local atual: evita procurar de novo.
    metar_station: Mutex<Option<(Location, metar::MetarStation)>>,
    rain_station: Mutex<Option<(Location, river::Station)>>,
    /// Lista de estações da Defesa Civil RS (~300 KB): reaproveitada por 5 min.
    dc_stations: Mutex<Option<(Instant, Vec<Value>)>>,
    /// Imagens de satélite já buscadas (camada → quando, para onde, dados), para trocar de mapa
    /// sem novo pedido.
    maps: Mutex<HashMap<String, (Instant, Location, Value)>>,
    temps: Mutex<maps::Temps>,
    /// Último resultado do widget de estação (24 h).
    station: Mutex<Option<Value>>,
    alerts: Mutex<AlertState>,
    /// Uma verificação de alertas por vez.
    alerts_busy: tauri::async_runtime::Mutex<()>,
}

/// Argumentos do WebView2, iguais em TODAS as janelas (o WebView2 recusa janelas com
/// argumentos diferentes no mesmo ambiente). Os dois primeiros são os padrão do wry;
/// os últimos fazem widgets e janela principal dividirem um único processo de renderização,
/// em vez de um processo (~30 MB) por janela.
#[cfg(desktop)]
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --renderer-process-limit=1 --process-per-site";

/// Distância máxima para usar uma estação da Defesa Civil RS na aba Estação.
const DC_MAX_KM: f64 = 80.0;

fn same_place(a: &Location, b: &Location) -> bool {
    river::haversine_km(a.lat, a.lon, b.lat, b.lon) < 1.0
}

// ---------- Comandos chamados pelo frontend ----------

#[tauri::command]
fn get_config(state: tauri::State<AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn get_weather(state: tauri::State<AppState>) -> Option<Value> {
    state.weather.lock().unwrap().clone()
}

#[tauri::command]
fn get_river(state: tauri::State<AppState>) -> Option<Value> {
    state.river.lock().unwrap().clone()
}

#[tauri::command]
fn get_radar(state: tauri::State<AppState>) -> Option<Value> {
    state.radar.lock().unwrap().clone()
}

/// Imagem mais recente de um mapa do Painel: "ir", "clouds" ou "soil".
#[tauri::command]
async fn get_map(app: AppHandle, layer: String) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let loc = state.config.lock().unwrap().location.clone();
    let cached = state
        .maps
        .lock()
        .unwrap()
        .get(&layer)
        .filter(|(at, place, _)| {
            at.elapsed() < Duration::from_secs(300) && place.lat == loc.lat && place.lon == loc.lon
        })
        .map(|(_, _, data)| data.clone());
    if let Some(data) = cached {
        return Ok(data);
    }
    let data = maps::image(&layer, &loc).await?;
    state.maps.lock().unwrap().insert(layer, (Instant::now(), loc, data.clone()));
    Ok(data)
}

/// Temperatura numa área do mapa: [x0, y0, x1, y1] em pontos da malha a partir do local.
#[tauri::command]
async fn get_temperature(app: AppHandle, area: [i32; 4]) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let loc = state.config.lock().unwrap().location.clone();
    maps::temperature(&state.temps, &loc, area).await
}

/// Botão "Detectar agora" das configurações: só devolve o local, quem salva é o formulário.
#[tauri::command]
async fn detect_location(app: AppHandle) -> Result<Location, String> {
    geo::detect(&app).await
}

#[tauri::command]
async fn refresh(app: AppHandle) -> Result<(), String> {
    tokio::join!(refresh_all(&app), refresh_alerts(&app, true));
    Ok(())
}

#[tauri::command]
fn get_alerts(state: tauri::State<AppState>) -> Option<Value> {
    state.alerts.lock().unwrap().latest.clone()
}

/// CSS livre do usuário: `custom.css` na pasta de configuração. Sobrepõe o tema.
#[tauri::command]
fn get_custom_css(app: AppHandle) -> String {
    fs::read_to_string(config::dir(&app).join("custom.css")).unwrap_or_default()
}

#[tauri::command]
async fn search_places(query: String) -> Result<Value, String> {
    weather::search_places(&query).await
}

#[tauri::command]
async fn nearby_stations(app: AppHandle, lat: f64, lon: f64) -> Result<Vec<river::Station>, String> {
    river::nearby(&app, lat, lon, 30, true).await
}

/// Seletor de período do gráfico do rio (painel). Salva e atualiza o rio na hora.
#[tauri::command]
async fn set_river_hours(app: AppHandle, hours: u64) -> Result<(), String> {
    app.state::<AppState>().config.lock().unwrap().river_hours = hours.clamp(6, 720);
    save_and_announce(&app);
    refresh_river(&app).await
}

/// Aba "Estação". Prioridade: estação da Defesa Civil RS a até 80 km (completa e próxima).
/// Sem ela (fora do RS ou sem dados): METAR do aeroporto mais próximo + chuva da ANA.
/// A aba busca sob demanda; o widget de estação entra na atualização periódica (24 h).
#[tauri::command]
async fn station_data(app: AppHandle, hours: u64) -> Value {
    fetch_station(&app, hours).await
}

#[tauri::command]
fn get_station(state: tauri::State<AppState>) -> Option<Value> {
    state.station.lock().unwrap().clone()
}

async fn fetch_station(app: &AppHandle, hours: u64) -> Value {
    let hours = hours.clamp(1, 168);
    let loc = app.state::<AppState>().config.lock().unwrap().location.clone();
    let dc_error = match dc_part(app, &loc, hours).await {
        Ok(dc) => return json!({ "location": loc, "hours": hours, "source": "defesacivil", "dc": dc }),
        Err(e) => e,
    };
    let (metar, rain) = tokio::join!(metar_part(app, &loc, hours), rain_part(app, &loc, hours));
    json!({
        "location": loc,
        "hours": hours,
        "source": "metar",
        "dc_error": dc_error,
        "metar": metar.unwrap_or_else(|e| json!({ "error": e })),
        "rain": rain.unwrap_or_else(|e| json!({ "error": e })),
    })
}

async fn dc_part(app: &AppHandle, loc: &Location, hours: u64) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let cached = state
        .dc_stations
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(t, _)| t.elapsed() < Duration::from_secs(300))
        .map(|(_, l)| l.clone());
    let list = match cached {
        Some(l) => l,
        None => {
            let l = defesacivil::stations().await?;
            *state.dc_stations.lock().unwrap() = Some((Instant::now(), l.clone()));
            l
        }
    };
    let station = defesacivil::nearest(&list, loc.lat, loc.lon, DC_MAX_KM)
        .ok_or_else(|| format!("nenhuma estação da Defesa Civil RS ativa a menos de {DC_MAX_KM} km"))?;
    let code = station["codigo"].as_str().unwrap_or_default().to_string();
    let items = defesacivil::historic(&code, hours).await?;
    Ok(json!({ "station": station, "items": items }))
}

async fn metar_part(app: &AppHandle, loc: &Location, hours: u64) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let cached = state
        .metar_station
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(l, _)| same_place(l, loc))
        .map(|(_, s)| s.clone());
    let station = match cached {
        Some(s) => s,
        None => {
            let s = metar::nearest(loc.lat, loc.lon).await?;
            *state.metar_station.lock().unwrap() = Some((loc.clone(), s.clone()));
            s
        }
    };
    let obs = metar::observations(&station.id, hours).await?;
    Ok(json!({ "station": station, "obs": obs }))
}

async fn rain_part(app: &AppHandle, loc: &Location, hours: u64) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let cached = state
        .rain_station
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(l, _)| same_place(l, loc))
        .map(|(_, s)| s.clone());
    // Usa a estação já escolhida; se ela parar de mandar dados, procura outra.
    if let Some(s) = cached {
        if let Ok(series) = river::fetch_rain(&s.code, hours as i64).await {
            return Ok(json!({ "station": s, "series": series }));
        }
    }
    match river::nearest_rain(app, loc.lat, loc.lon, 60.0, hours as i64).await? {
        Some((s, series)) => {
            *state.rain_station.lock().unwrap() = Some((loc.clone(), s.clone()));
            Ok(json!({ "station": s, "series": series }))
        }
        None => Err("nenhuma estação da ANA com dados de chuva a menos de 60 km".into()),
    }
}

/// Ajusta a altura da janela do widget ao conteúdo (a largura continua a do usuário).
/// Chamado pelo frontend sempre que o conteúdo muda de tamanho.
#[tauri::command]
async fn fit_widget(app: AppHandle, id: String, height: f64) -> Result<(), String> {
    #[cfg(mobile)]
    {
        let _ = (app, id, height);
        return Ok(()); // no celular não há widgets de área de trabalho
    }
    #[cfg(desktop)]
    let win = app
        .get_webview_window(&format!("{WIDGET_PREFIX}{id}"))
        .ok_or_else(|| format!("widget não aberto: {id}"))?;
    #[cfg(desktop)]
    {
        let scale = win.scale_factor().map_err(|e| e.to_string())?;
        let width = win.inner_size().map_err(|e| e.to_string())?.to_logical::<f64>(scale).width;
        win.set_size(LogicalSize::new(width, height.clamp(60.0, 900.0)))
            .map_err(|e| e.to_string())
    }
}

/// Botão × de um widget: desliga e fecha. Dá para religar em Configurações › Widgets.
#[tauri::command]
async fn disable_widget(app: AppHandle, id: String) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut cfg = state.config.lock().unwrap();
        let w = cfg
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| format!("widget desconhecido: {id}"))?;
        w.enabled = false;
    }
    #[cfg(desktop)]
    if let Some(win) = app.get_webview_window(&format!("{WIDGET_PREFIX}{id}")) {
        let _ = win.destroy();
    }
    save_and_announce(&app);
    Ok(())
}

/// Abre a janela principal numa aba ("painel" ou "config"). `async`: cria janela.
#[tauri::command]
async fn show_main(app: AppHandle, tab: String) {
    open_main(&app, &tab);
}

/// Salva o que veio da janela de configurações e aplica na hora.
/// `async` porque cria janelas: comando síncrono que cria janela trava no Windows.
#[tauri::command]
async fn save_settings(app: AppHandle, mut config: Config) -> Result<(), String> {
    let state = app.state::<AppState>();
    let needs_station;
    {
        let current = state.config.lock().unwrap();
        // Estação automática: escolhe de novo se o local mudou, se não há estação
        // ou se a opção acabou de ser ligada.
        needs_station = config.auto_station
            && (config.river.is_none()
                || !current.auto_station
                || river::haversine_km(
                    current.location.lat,
                    current.location.lon,
                    config.location.lat,
                    config.location.lon,
                ) > 1.0);
        // Posição e tamanho vêm de onde o usuário arrastou, não do formulário.
        for w in config.widgets.iter_mut() {
            if let Some(c) = current.widgets.iter().find(|c| c.id == w.id) {
                (w.x, w.y, w.width, w.height) = (c.x, c.y, c.width, c.height);
            }
        }
        let old_code = current.river.as_ref().map(|r| r.code.clone());
        if old_code != config.river.as_ref().map(|r| r.code.clone()) {
            *state.river.lock().unwrap() = None;
        }
    }
    config.refresh_minutes = config.refresh_minutes.max(5);
    config.alerts_notify_level = config.alerts_notify_level.min(3);
    config.river_rise_cm = config.river_rise_cm.map(|c| c.clamp(5.0, 500.0));
    config::save(&app, &config).map_err(|e| format!("erro ao salvar: {e}"))?;
    apply_autostart(&app, config.autostart);
    *state.config.lock().unwrap() = config;
    apply_widgets(&app);
    let _ = app.emit("config-updated", ());
    spawn_alerts(&app);
    if needs_station {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = pick_station(&app).await {
                eprintln!("estação automática: {e}");
            }
            refresh_all(&app).await;
        });
    } else {
        spawn_refresh(&app);
    }
    Ok(())
}

// ---------- Dados ----------

async fn refresh_weather(app: &AppHandle) -> Result<(), String> {
    let loc = app.state::<AppState>().config.lock().unwrap().location.clone();
    let data = weather::fetch(&loc).await?;
    *app.state::<AppState>().weather.lock().unwrap() = Some(data.clone());
    app.emit("weather-updated", data).map_err(|e| e.to_string())
}

async fn refresh_river(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let cfg = state.config.lock().unwrap().river.clone();
    let Some(cfg) = cfg else {
        *state.river.lock().unwrap() = None;
        return app.emit("river-updated", Value::Null).map_err(|e| e.to_string());
    };
    let (hours, every) = {
        let c = state.config.lock().unwrap();
        (c.river_hours.clamp(6, 720), c.refresh_minutes.max(5))
    };
    // Período longo falhou? Tenta 48 h antes de desistir, e avisa o usuário.
    let (result, shown_hours, notice) = match river::fetch_levels(&cfg.code, hours as i64).await {
        Ok(r) => (Ok(r), hours, None),
        Err(e) if hours > 48 => match river::fetch_levels(&cfg.code, 48).await {
            Ok(r) => {
                let notice = format!("Não deu para carregar {}; mostrando as últimas 48 h. {e}", period_label(hours));
                (Ok(r), 48, Some(notice))
            }
            Err(e2) => (Err(e2), hours, None),
        },
        Err(e) => (Err(e), hours, None),
    };
    let retry = format!("Nova tentativa na próxima atualização (a cada {every} min).");
    let data = {
        let mut slot = state.river.lock().unwrap();
        match &result {
            Ok(readings) => {
                *slot = Some(json!({
                    "code": cfg.code, "hours": shown_hours, "readings": readings, "notice": notice,
                }))
            }
            Err(e) => {
                let same_station = slot.as_ref().is_some_and(|s| s["code"] == cfg.code.as_str() && s["readings"].is_array());
                if same_station {
                    // Mantém as leituras anteriores e só avisa que estão desatualizadas.
                    if let Some(s) = slot.as_mut() {
                        s["notice"] = json!(format!("Mostrando as últimas leituras obtidas. {e} {retry}"));
                    }
                } else {
                    *slot = Some(json!({ "code": cfg.code, "error": format!("{e} {retry}") }));
                }
            }
        }
        slot.clone()
    };
    #[cfg(desktop)]
    {
        let rise = state.config.lock().unwrap().river_rise_cm;
        let readings = result.as_deref().unwrap_or_default();
        for n in avisos::river(&config::dir(app), &cfg, rise, readings, chrono::Utc::now().timestamp_millis()) {
            if let Err(e) = app.notification().builder().title(n.title).body(n.body).show() {
                eprintln!("notificação: {e}");
            }
        }
    }
    app.emit("river-updated", data).map_err(|e| e.to_string())?;
    publish_alerts(app); // o nível pode ter chegado a uma cota
    result.map(|_| ())
}

fn period_label(hours: u64) -> String {
    match hours {
        h if h % 24 == 0 && h > 48 => format!("{} dias", h / 24),
        h => format!("{h} h"),
    }
}

async fn refresh_radar(app: &AppHandle) -> Result<(), String> {
    let data = weather::radar_frames().await?;
    *app.state::<AppState>().radar.lock().unwrap() = Some(data.clone());
    app.emit("radar-updated", data).map_err(|e| e.to_string())
}

/// Busca todas as fontes ao mesmo tempo: uma fonte lenta (ex.: ANA fora do ar, 60 s)
/// não atrasa as outras.
async fn refresh_all(app: &AppHandle) {
    let (weather, river, radar, ()) = tokio::join!(
        refresh_weather(app),
        refresh_river(app),
        refresh_radar(app),
        refresh_station(app),
    );
    if let Err(e) = weather {
        eprintln!("{e}");
    }
    if let Err(e) = river {
        eprintln!("rio: {e}");
    }
    if let Err(e) = radar {
        eprintln!("radar: {e}");
    }
}

/// Widget de estação: só busca se ele estiver ativo (evita requisições à toa).
async fn refresh_station(app: &AppHandle) {
    let state = app.state::<AppState>();
    let wanted = state
        .config
        .lock()
        .unwrap()
        .widgets
        .iter()
        .any(|w| w.kind == "station" && w.enabled);
    if !wanted {
        return;
    }
    let data = fetch_station(app, 24).await;
    *state.station.lock().unwrap() = Some(data.clone());
    let _ = app.emit("station-updated", data);
}

// ---------- Alertas ----------

/// Android: hora da última verificação em segundo plano, em ms.
#[tauri::command]
fn last_background_check(app: AppHandle) -> Option<i64> {
    #[cfg(mobile)]
    return avisos::checked_at(&config::dir(&app));
    #[cfg(desktop)]
    {
        let _ = app;
        None
    }
}

/// Android: pede um aviso de teste, que o segundo plano envia quando o app sai da tela.
#[tauri::command]
fn test_notification(app: AppHandle) -> Result<(), String> {
    #[cfg(mobile)]
    return fs::write(config::dir(&app).join(avisos::TEST_FLAG), "").map_err(|e| e.to_string());
    #[cfg(desktop)]
    {
        app.notification()
            .builder()
            .title("Teste do Fluvia")
            .body("Os avisos estão chegando. Isto não é um alerta.")
            .show()
            .map_err(|e| e.to_string())
    }
}

/// Consulta as fontes de alerta para o município do local. Devolve `false` se alguma falhou.
/// `manual`: pedido pelo usuário ("Atualizar agora").
async fn refresh_alerts(app: &AppHandle, manual: bool) -> bool {
    let state = app.state::<AppState>();
    let _one_at_a_time = state.alerts_busy.lock().await;
    let (enabled, loc) = {
        let c = state.config.lock().unwrap();
        (c.alerts_enabled, c.location.clone())
    };
    if !enabled {
        publish_alerts(app);
        return true;
    }
    let known = {
        let mut a = state.alerts.lock().unwrap();
        let known = a.place.as_ref().filter(|(l, _)| same_place(l, &loc)).map(|(_, m)| m.clone());
        if known.is_none() {
            // Local novo: os alertas do município anterior não valem mais.
            a.place = None;
            (a.inmet, a.cemaden, a.civil) = Default::default();
        }
        known
    };
    let place = match known {
        Some(m) => Ok(m),
        None => geo::municipality(loc.lat, loc.lon).await,
    };
    {
        let mut a = state.alerts.lock().unwrap();
        a.place_error = place.as_ref().err().cloned();
        if let Ok(m) = &place {
            a.place = Some((loc.clone(), m.clone()));
        }
    }
    let ok = match place {
        Ok(Some(m)) => {
            let (inmet, cemaden) = tokio::join!(alerts::fetch_inmet(&m.ibge), alerts::fetch_cemaden(&m.ibge));
            let ok = inmet.is_ok() && cemaden.is_ok();
            let now = chrono::Utc::now().timestamp_millis();
            {
                let mut a = state.alerts.lock().unwrap();
                a.inmet.update(inmet, now);
                a.cemaden.update(cemaden, now);
            }
            publish_alerts(app); // a Defesa Civil demora: mostra logo o que já chegou
            refresh_civil(app, &m, &loc, manual).await && ok
        }
        Ok(None) => true,
        Err(e) => {
            eprintln!("alertas: {e}");
            false
        }
    };
    publish_alerts(app);
    ok
}

/// Alertas da Defesa Civil. Pausa em conexão limitada, por causa do tamanho da lista.
#[cfg(desktop)]
async fn refresh_civil(app: &AppHandle, place: &geo::Municipality, loc: &Location, manual: bool) -> bool {
    let state = app.state::<AppState>();
    if !state.config.lock().unwrap().alerts_civil_defense {
        state.alerts.lock().unwrap().civil = Default::default();
        return true;
    }
    let now = || chrono::Utc::now().timestamp_millis();
    let every = if manual { CIVIL_MANUAL_MS } else { CIVIL_EVERY_MS };
    if state.alerts.lock().unwrap().civil.ok_at.is_some_and(|t| now() - t < every) {
        return true;
    }
    if net::metered() {
        let paused = "A consulta à Defesa Civil está pausada porque esta conexão é limitada.".to_string();
        state.alerts.lock().unwrap().civil.update(Err(paused), now());
        return true;
    }
    let result = alerts::fetch_civil(place, loc.lat, loc.lon).await;
    let ok = result.is_ok();
    state.alerts.lock().unwrap().civil.update(result, now());
    ok
}

/// No celular a lista só é baixada no Wi-Fi e a cada 3 h, dividida com o segundo plano.
#[cfg(mobile)]
async fn refresh_civil(app: &AppHandle, place: &geo::Municipality, loc: &Location, _manual: bool) -> bool {
    let state = app.state::<AppState>();
    let on = state.config.lock().unwrap().alerts_civil_defense;
    let civil = if on { avisos::civil(&config::dir(app), place, loc).await } else { Default::default() };
    state.alerts.lock().unwrap().civil = civil;
    true
}

/// Monta a lista atual (fontes + cotas do rio), manda para as janelas e notifica o que for novo.
fn publish_alerts(app: &AppHandle) {
    let state = app.state::<AppState>();
    let cfg = state.config.lock().unwrap().clone();
    let river = state.river.lock().unwrap().clone();
    let now = chrono::Utc::now().timestamp_millis();
    let mut a = state.alerts.lock().unwrap();
    let mut fresh = vec![];
    let data = if cfg.alerts_enabled {
        let river = cfg.river.as_ref().zip(river).and_then(|(r, data)| alerts::river_level(&mut a.records, &data, r, now));
        let items = alerts::merge(&[&a.civil.items, &a.inmet.items, &a.cemaden.items, river.as_slice()], now);
        // No celular quem notifica é a verificação em segundo plano (avisos.rs), com registro próprio.
        fresh = alerts::to_notify(&mut a.records, &items, if cfg!(desktop) { cfg.alerts_notify_level } else { 0 }, now);
        if let Err(e) = fs::write(alert_records_file(app), json!(a.records).to_string()) {
            eprintln!("alertas notificados: {e}");
        }
        let source = |name: &str, s: &alerts::Source| json!({ "name": name, "error": s.error, "ok_at": s.ok_at });
        let mut sources = vec![source("INMET", &a.inmet), source("CEMADEN", &a.cemaden)];
        if cfg.alerts_civil_defense {
            sources.push(source("Defesa Civil", &a.civil));
        }
        json!({
            "enabled": true,
            "place": cfg.location.name,
            "outside": matches!(&a.place, Some((_, None))),
            "error": a.place_error,
            "sources": sources,
            "items": items,
        })
    } else {
        json!({ "enabled": false })
    };
    a.latest = Some(data.clone());
    drop(a);
    let _ = app.emit("alerts-updated", data);
    notify_alerts(app, &fresh, &cfg.location.name);
}

fn alert_records_file(app: &AppHandle) -> std::path::PathBuf {
    config::dir(app).join("alertas_notificados.json")
}

/// O mais grave ganha a própria notificação; se houver muitos, os outros viram um resumo.
#[cfg(desktop)]
fn notify_alerts(app: &AppHandle, fresh: &[alerts::Alert], place: &str) {
    let show = |title: String, body: String| {
        if let Err(e) = app.notification().builder().title(title).body(body).show() {
            eprintln!("notificação: {e}");
        }
    };
    let single = if fresh.len() > 3 { 2 } else { fresh.len() };
    for a in &fresh[..single] {
        let (title, body) = alerts::notification(a, place);
        show(title, body);
    }
    if fresh.len() > single {
        show(format!("Mais {} alertas para {place}", fresh.len() - single), "Abra o Fluvia para ver todos.".into());
    }
}

/// No celular quem notifica é a verificação em segundo plano (avisos.rs).
#[cfg(mobile)]
fn notify_alerts(_app: &AppHandle, _fresh: &[alerts::Alert], _place: &str) {}

fn spawn_alerts(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_alerts(&app, false).await;
    });
}

fn spawn_alerts_loop(app: &AppHandle, first_run: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if first_run {
            // O local ainda é o padrão: espera a localização automática para não avisar da cidade errada.
            tokio::time::sleep(Duration::from_secs(45)).await;
        }
        loop {
            let ok = refresh_alerts(&app, false).await;
            tokio::time::sleep(if ok { ALERTS_EVERY } else { ALERTS_RETRY }).await;
        }
    });
}

fn save_and_announce(app: &AppHandle) {
    save_config(app);
    let _ = app.emit("config-updated", ());
}

/// Troca a estação do rio pela mais próxima do local atual que esteja mandando dados.
/// Mantém as cotas se a estação escolhida for a mesma.
async fn pick_station(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let loc = state.config.lock().unwrap().location.clone();
    let Some(s) = river::nearest_with_data(app, loc.lat, loc.lon, STATION_MAX_KM).await? else {
        return Err(format!("nenhuma estação com dados a menos de {STATION_MAX_KM} km"));
    };
    {
        let mut cfg = state.config.lock().unwrap();
        if cfg.river.as_ref().is_some_and(|r| r.code == s.code) {
            return Ok(());
        }
        cfg.river = Some(RiverCfg {
            code: s.code,
            name: s.name,
            river: s.river,
            alert_cm: None,
            flood_cm: None,
        });
        if let Some(w) = cfg.widgets.iter_mut().find(|w| w.kind == "river") {
            w.enabled = true;
        }
    }
    *state.river.lock().unwrap() = None;
    apply_widgets(app);
    save_and_announce(app);
    Ok(())
}

/// Detecta a localização (se ligado) e, se ela mudou, escolhe a estação mais próxima (se ligado).
/// Devolve `true` se o local ou a estação mudaram (aí os dados precisam ser buscados de novo).
async fn auto_locate(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    *state.last_locate.lock().unwrap() = Some(Instant::now());
    let (auto_location, auto_station, has_river, current, river_before) = {
        let cfg = state.config.lock().unwrap();
        let river = cfg.river.as_ref().map(|r| r.code.clone());
        (cfg.auto_location, cfg.auto_station, cfg.river.is_some(), cfg.location.clone(), river)
    };
    let mut moved = false;
    if auto_location {
        match geo::detect(app).await {
            Ok(loc) => {
                moved = river::haversine_km(current.lat, current.lon, loc.lat, loc.lon) > LOCATE_MIN_KM;
                if moved {
                    state.config.lock().unwrap().location = loc;
                    save_and_announce(app);
                    spawn_alerts(app);
                }
            }
            Err(e) => eprintln!("localização automática: {e}"),
        }
    }
    if auto_station && (moved || !has_river) {
        if let Err(e) = pick_station(app).await {
            eprintln!("estação automática: {e}");
        }
    }
    let river_after = state.config.lock().unwrap().river.as_ref().map(|r| r.code.clone());
    moved || river_after != river_before
}

fn spawn_refresh(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { refresh_all(&app).await });
}

/// Atualiza os dados em intervalo fixo enquanto o app estiver aberto.
fn spawn_refresh_loop(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            // Dados do local atual primeiro: GPS ou ANA lentos não podem atrasar clima e radar.
            refresh_all(&app).await;
            let last = *app.state::<AppState>().last_locate.lock().unwrap();
            if last.is_none_or(|t| t.elapsed() >= LOCATE_EVERY) && auto_locate(&app).await {
                refresh_all(&app).await;
            }
            let mins = app.state::<AppState>().config.lock().unwrap().refresh_minutes.max(5);
            tokio::time::sleep(Duration::from_secs(mins * 60)).await;
        }
    });
}

// ---------- Janelas ----------
// Widgets de área de trabalho, bandeja e iniciar com o sistema só existem no PC (cfg desktop).
// No celular há uma janela só (a principal), criada na inicialização.

#[cfg(desktop)]
fn open_widget(app: &AppHandle, w: &WidgetCfg) -> tauri::Result<()> {
    let label = format!("{WIDGET_PREFIX}{}", w.id);
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(format!("Fluvia - {}", w.id))
        .inner_size(w.width, w.height)
        .position(w.x, w.y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .skip_taskbar(true)
        .resizable(true)
        // Arrastar usa a "barra de título" invisível: sem isto, duplo clique maximiza o widget.
        .maximizable(false)
        .minimizable(false)
        .min_inner_size(160.0, 60.0)
        .max_inner_size(900.0, 900.0)
        .always_on_top(w.always_on_top)
        .always_on_bottom(!w.always_on_top)
        .additional_browser_args(BROWSER_ARGS)
        .build()?;
    set_desktop_owner(&win, !w.always_on_top);
    Ok(())
}

/// Widgets presos ao desktop passam a ter o Progman (a área de trabalho) como dono.
/// Assim o "Mostrar área de trabalho" (Win+D) não os esconde.
#[cfg(windows)]
fn set_desktop_owner(win: &tauri::WebviewWindow, on_desktop: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetWindowLongPtrW, GWLP_HWNDPARENT};
    let Ok(hwnd) = win.hwnd() else { return };
    let class: Vec<u16> = "Progman\0".encode_utf16().collect();
    unsafe {
        let owner = if on_desktop {
            FindWindowW(class.as_ptr(), std::ptr::null())
        } else {
            std::ptr::null_mut()
        };
        SetWindowLongPtrW(hwnd.0 as _, GWLP_HWNDPARENT, owner as isize);
    }
}

#[cfg(all(desktop, not(windows)))]
fn set_desktop_owner(_win: &tauri::WebviewWindow, _on_desktop: bool) {}

#[cfg(mobile)]
fn apply_widgets(_app: &AppHandle) {}

/// Aplica o config atual: abre widgets ativos, fecha os inativos, reposiciona os abertos.
#[cfg(desktop)]
fn apply_widgets(app: &AppHandle) {
    let widgets = app.state::<AppState>().config.lock().unwrap().widgets.clone();
    for w in &widgets {
        let label = format!("{WIDGET_PREFIX}{}", w.id);
        match (w.enabled, app.get_webview_window(&label)) {
            (true, Some(win)) => {
                let _ = win.set_position(LogicalPosition::new(w.x, w.y));
                let _ = win.set_size(LogicalSize::new(w.width, w.height));
                let _ = win.set_always_on_top(w.always_on_top);
                let _ = win.set_always_on_bottom(!w.always_on_top);
                set_desktop_owner(&win, !w.always_on_top);
                let _ = win.show();
            }
            (true, None) => {
                if let Err(e) = open_widget(app, w) {
                    eprintln!("erro ao abrir widget {}: {e}", w.id);
                }
            }
            (false, Some(win)) => {
                let _ = win.destroy();
            }
            (false, None) => {}
        }
    }
}

/// Janela principal: criada só quando pedida e destruída ao fechar (não fica na memória).
/// `tab` escolhe a aba inicial: "painel" ou "config".
#[cfg(desktop)]
fn open_main(app: &AppHandle, tab: &str) {
    let tab = if tab == "config" { "config" } else { "painel" };
    if let Some(win) = app.get_webview_window(MAIN_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = app.emit_to(MAIN_LABEL, "open-tab", tab);
        return;
    }
    let result = WebviewWindowBuilder::new(app, MAIN_LABEL, WebviewUrl::App("index.html".into()))
        .title("Fluvia")
        .initialization_script(&format!("window.__APPCLIMA_TAB = \"{tab}\";"))
        .inner_size(760.0, 760.0)
        .min_inner_size(460.0, 420.0)
        .center()
        .additional_browser_args(BROWSER_ARGS)
        .build();
    if let Err(e) = result {
        eprintln!("erro ao abrir a janela principal: {e}");
    }
}

/// Celular: a janela principal é a única e já existe; só troca de aba.
#[cfg(mobile)]
fn open_main(app: &AppHandle, tab: &str) {
    let tab = if tab == "config" { "config" } else { "painel" };
    let _ = app.emit_to(MAIN_LABEL, "open-tab", tab);
}

/// Celular: cria a janela principal (tela cheia) na inicialização.
#[cfg(mobile)]
fn create_mobile_window(app: &AppHandle, tab: &str) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, MAIN_LABEL, WebviewUrl::App("index.html".into()))
        .initialization_script(&format!("window.__APPCLIMA_TAB = \"{tab}\";"))
        .build()?;
    Ok(())
}

#[cfg(desktop)]
fn apply_autostart(app: &AppHandle, on: bool) {
    let autolaunch = app.autolaunch();
    let _ = if on { autolaunch.enable() } else { autolaunch.disable() };
}

#[cfg(mobile)]
fn apply_autostart(_app: &AppHandle, _on: bool) {}

#[cfg(desktop)]
fn reload_config(app: &AppHandle) {
    let (cfg, _) = config::load(app);
    *app.state::<AppState>().config.lock().unwrap() = cfg;
    apply_widgets(app);
    let _ = app.emit("config-updated", ());
    spawn_refresh(app);
}

fn save_config(app: &AppHandle) {
    let cfg = app.state::<AppState>().config.lock().unwrap().clone();
    if let Err(e) = config::save(app, &cfg) {
        eprintln!("erro ao salvar config: {e}");
    }
}

/// Se algum widget estiver oculto, mostra todos; senão, oculta todos.
#[cfg(desktop)]
fn toggle_widgets(app: &AppHandle) {
    let widgets: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(WIDGET_PREFIX))
        .map(|(_, w)| w)
        .collect();
    let any_hidden = widgets.iter().any(|w| !w.is_visible().unwrap_or(false));
    for win in &widgets {
        let _ = if any_hidden { win.show() } else { win.hide() };
    }
}

#[cfg(desktop)]
fn open_config_folder(app: &AppHandle) {
    let dir = config::dir(app);
    let _ = fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
}

// ---------- Inicialização ----------

/// Bandeja do sistema (só no PC).
#[cfg(desktop)]
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_i = MenuItem::with_id(app, "open", "Abrir Fluvia", true, None::<&str>)?;
    let settings_i = MenuItem::with_id(app, "settings", "Configurações…", true, None::<&str>)?;
    let refresh_i = MenuItem::with_id(app, "refresh", "Atualizar agora", true, None::<&str>)?;
    let toggle_i = MenuItem::with_id(app, "toggle", "Mostrar/ocultar widgets", true, None::<&str>)?;
    let reload_i = MenuItem::with_id(app, "reload", "Recarregar config.json", true, None::<&str>)?;
    let folder_i = MenuItem::with_id(app, "folder", "Abrir pasta de configuração", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open_i, &settings_i, &refresh_i, &toggle_i, &reload_i, &folder_i, &sep, &quit_i],
    )?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Fluvia")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => open_main(app, "painel"),
            "settings" => open_main(app, "config"),
            "refresh" => spawn_refresh(app),
            "toggle" => toggle_widgets(app),
            "reload" => reload_config(app),
            "folder" => open_config_folder(app),
            "quit" => {
                save_config(app);
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Guarda posição e tamanho quando o usuário move ou redimensiona um widget (só no PC).
#[cfg(desktop)]
fn on_widget_window_event(window: &tauri::Window, event: &WindowEvent) {
    let Some(id) = window.label().strip_prefix(WIDGET_PREFIX) else {
        return;
    };
    // Maximizado ou minimizado não é posição/tamanho escolhido pelo usuário: não salva.
    if window.is_maximized().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let state = window.state::<AppState>();
    let mut cfg = state.config.lock().unwrap();
    let Some(w) = cfg.widgets.iter_mut().find(|w| w.id == id) else {
        return;
    };
    match event {
        WindowEvent::Moved(pos) => {
            let p = pos.to_logical::<f64>(scale);
            w.x = p.x;
            w.y = p.y;
        }
        WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
            let s = size.to_logical::<f64>(scale);
            w.width = s.width;
            w.height = s.height;
        }
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        // Precisa ser o primeiro plugin: se o app já estiver aberto, a nova execução
        // só abre a janela do que está rodando e se encerra (sem widgets duplicados).
        // Em outra tarefa: criar a janela dentro do aviso trava o app se ele ainda está iniciando.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { open_main(&app, "painel") });
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_notification::init())
        .on_window_event(on_widget_window_event);
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_geolocation::init()).plugin(tauri_plugin_notification::init());

    builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_weather,
            get_river,
            get_radar,
            get_map,
            get_temperature,
            get_alerts,
            detect_location,
            refresh,
            get_custom_css,
            search_places,
            nearby_stations,
            save_settings,
            set_river_hours,
            disable_widget,
            fit_widget,
            station_data,
            get_station,
            show_main,
            last_background_check,
            test_notification
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let (cfg, first_run) = config::load(&handle);
            apply_autostart(&handle, cfg.autostart);
            let records = fs::read_to_string(alert_records_file(&handle))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();

            app.manage(AppState {
                config: Mutex::new(cfg),
                weather: Mutex::new(None),
                river: Mutex::new(None),
                radar: Mutex::new(None),
                last_locate: Mutex::new(None),
                metar_station: Mutex::new(None),
                rain_station: Mutex::new(None),
                dc_stations: Mutex::new(None),
                maps: Mutex::new(HashMap::new()),
                temps: Default::default(),
                station: Mutex::new(None),
                alerts: Mutex::new(AlertState { records, ..Default::default() }),
                alerts_busy: Default::default(),
            });

            #[cfg(desktop)]
            {
                apply_widgets(&handle);
                if first_run {
                    open_main(&handle, "config");
                }
                setup_tray(app)?;
            }
            #[cfg(mobile)]
            create_mobile_window(&handle, if first_run { "config" } else { "painel" })?;

            spawn_refresh_loop(&handle);
            spawn_alerts_loop(&handle, first_run);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Fluvia")
        .run(|app, event| match event {
            // PC: sem janelas abertas o app continua vivo na bandeja.
            #[cfg(desktop)]
            RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
            RunEvent::Exit => save_config(app),
            _ => {}
        });
}