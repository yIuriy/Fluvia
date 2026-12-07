mod config;
mod defesacivil;
mod geo;
mod metar;
mod net;
mod river;
mod weather;

use config::{Config, Location, RiverCfg};
use serde_json::{json, Value};
use std::{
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
const WIDGET_PREFIX: &str = "widget-";
/// Janela principal (abas Painel e Configurações). Só existe enquanto está aberta.
const MAIN_LABEL: &str = "main";
/// Intervalo entre detecções automáticas de localização.
const LOCATE_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Só troca de local se a nova posição estiver a mais disso da atual (evita oscilação).
const LOCATE_MIN_KM: f64 = 5.0;
/// Distância máxima para escolher uma estação de nível automaticamente.
const STATION_MAX_KM: f64 = 100.0;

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
    /// Último resultado do widget de estação (24 h).
    station: Mutex<Option<Value>>,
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

/// Botão "Detectar agora" das configurações: só devolve o local, quem salva é o formulário.
#[tauri::command]
async fn detect_location(app: AppHandle) -> Result<Location, String> {
    geo::detect(&app).await
}

#[tauri::command]
async fn refresh(app: AppHandle) -> Result<(), String> {
    refresh_all(&app).await;
    Ok(())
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
    config::save(&app, &config).map_err(|e| format!("erro ao salvar: {e}"))?;
    apply_autostart(&app, config.autostart);
    *state.config.lock().unwrap() = config;
    apply_widgets(&app);
    let _ = app.emit("config-updated", ());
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
    app.emit("river-updated", data).map_err(|e| e.to_string())?;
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
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_main(app, "painel");
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .on_window_event(on_widget_window_event);
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_geolocation::init());

    builder
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_weather,
            get_river,
            get_radar,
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
            show_main
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let (cfg, first_run) = config::load(&handle);
            apply_autostart(&handle, cfg.autostart);

            app.manage(AppState {
                config: Mutex::new(cfg),
                weather: Mutex::new(None),
                river: Mutex::new(None),
                radar: Mutex::new(None),
                last_locate: Mutex::new(None),
                metar_station: Mutex::new(None),
                rain_station: Mutex::new(None),
                dc_stations: Mutex::new(None),
                station: Mutex::new(None),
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