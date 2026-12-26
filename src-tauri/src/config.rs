//! Configuração do usuário em `%APPDATA%\com.appclima.desktop\config.json`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, path::PathBuf, sync::OnceLock};
use tauri::{AppHandle, Manager};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub location: Location,
    /// Detecta a localização sozinho (Windows ou IP) ao iniciar e a cada 6 h.
    pub auto_location: bool,
    /// Escolhe sozinho a estação de nível mais próxima que esteja mandando dados.
    pub auto_station: bool,
    /// Período do gráfico do nível do rio, em horas (6 a 720).
    pub river_hours: u64,
    /// Opacidade do fundo do widget de tela inicial do Android (0 a 100). Lida pelo widget nativo.
    pub widget_opacity: u8,
    /// Verifica alertas do INMET e do CEMADEN para o município.
    pub alerts_enabled: bool,
    /// Inclui os alertas da Defesa Civil (~20 MB por consulta; no celular, só no Wi-Fi).
    pub alerts_civil_defense: bool,
    /// Gravidade mínima para notificar: 1 atenção, 2 perigo, 3 grande perigo, 0 = não notificar.
    pub alerts_notify_level: u8,
    /// Avisa quando o rio sobe isto (cm) em 6 h; `None` = desligado.
    pub river_rise_cm: Option<f64>,
    /// Android: notificação fixa e silenciosa com o nível do rio.
    pub river_status: bool,
    /// Intervalo de atualização dos dados, em minutos (mínimo 5).
    pub refresh_minutes: u64,
    /// Nome de um arquivo em `public/themes/` sem a extensão `.css`.
    pub theme: String,
    /// Inicia junto com o Windows.
    pub autostart: bool,
    pub widgets: Vec<WidgetCfg>,
    /// Estação fluviométrica da ANA usada pelo widget do rio.
    pub river: Option<RiverCfg>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RiverCfg {
    /// Código da estação na telemetria da ANA (só dígitos).
    pub code: String,
    pub name: String,
    pub river: String,
    /// Cota de alerta, em cm.
    pub alert_cm: Option<f64>,
    /// Cota de inundação, em cm.
    pub flood_cm: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Location {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetCfg {
    /// Identificador único; a janela recebe o label `widget-<id>`.
    pub id: String,
    /// Tipo de widget: chave em `renderers` no `src/widgets.js`.
    pub kind: String,
    pub enabled: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// `true` fica sobre as outras janelas; `false` fica preso ao desktop.
    pub always_on_top: bool,
    /// Opções extras do widget (ex.: `days` no forecast). Preservadas ao salvar.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for WidgetCfg {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: String::new(),
            enabled: true,
            x: 40.0,
            y: 40.0,
            width: 240.0,
            height: 150.0,
            always_on_top: false,
            extra: Map::new(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut forecast_extra = Map::new();
        forecast_extra.insert("days".into(), Value::from(5));
        let map = |layer: &str, x: f64, y: f64| WidgetCfg {
            id: format!("map-{layer}"),
            kind: "map".into(),
            enabled: false,
            x,
            y,
            width: 280.0,
            height: 290.0,
            extra: Map::from_iter([("layer".into(), Value::from(layer))]),
            ..Default::default()
        };
        Self {
            location: Location {
                name: "Porto Alegre".into(),
                lat: -30.03,
                lon: -51.23,
            },
            auto_location: true,
            auto_station: true,
            river_hours: 48,
            widget_opacity: 55,
            alerts_enabled: true,
            alerts_civil_defense: true,
            alerts_notify_level: 2,
            river_rise_cm: Some(30.0),
            river_status: false,
            refresh_minutes: 30,
            theme: "padrao".into(),
            autostart: false,
            widgets: vec![
                WidgetCfg {
                    id: "temp".into(),
                    kind: "temperature".into(),
                    ..Default::default()
                },
                WidgetCfg {
                    id: "forecast".into(),
                    kind: "forecast".into(),
                    y: 210.0,
                    height: 220.0,
                    extra: forecast_extra,
                    ..Default::default()
                },
                WidgetCfg {
                    id: "river".into(),
                    kind: "river".into(),
                    enabled: false,
                    y: 450.0,
                    height: 170.0,
                    ..Default::default()
                },
                WidgetCfg {
                    id: "station".into(),
                    kind: "station".into(),
                    enabled: false,
                    x: 300.0,
                    y: 290.0,
                    width: 260.0,
                    height: 210.0,
                    ..Default::default()
                },
                WidgetCfg {
                    id: "radar".into(),
                    kind: "radar".into(),
                    enabled: false,
                    x: 300.0,
                    width: 280.0,
                    height: 230.0,
                    ..Default::default()
                },
                WidgetCfg {
                    id: "alerts".into(),
                    kind: "alerts".into(),
                    enabled: false,
                    x: 300.0,
                    y: 520.0,
                    width: 280.0,
                    height: 180.0,
                    ..Default::default()
                },
                map("ir", 600.0, 40.0),
                map("clouds", 600.0, 350.0),
                map("temp", 900.0, 40.0),
                map("soil", 900.0, 350.0),
            ],
            river: None,
        }
    }
}

/// Maior largura/altura aceita para um widget ao carregar o config.
const MAX_WIDGET_SIZE: f64 = 900.0;

/// Pasta do config e dos caches. Perguntada só uma vez, em `load`, na inicialização: no Android,
/// a resposta depende da tela, e com ela já fechada a pergunta falha e derrubaria o app.
pub fn dir(app: &AppHandle) -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| app.path().app_config_dir().expect("pasta de configuração indisponível"))
        .clone()
}

/// Lê o config. Se o arquivo não existir, cria com os padrões e devolve `true` (primeira execução).
/// Se existir mas estiver inválido, usa os padrões sem sobrescrever o arquivo.
pub fn load(app: &AppHandle) -> (Config, bool) {
    let path = dir(app).join("config.json");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let mut cfg: Config = serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("config.json inválido ({e}); usando padrões");
                Config::default()
            });
            let defaults = Config::default().widgets;
            // Widgets criados em versões novas entram desligados em configs antigos.
            for w in &defaults {
                if !cfg.widgets.iter().any(|c| c.id == w.id) {
                    cfg.widgets.push(WidgetCfg { enabled: false, ..w.clone() });
                }
            }
            // Tamanho absurdo (ex.: salvo enquanto o widget estava maximizado) volta ao padrão.
            for w in cfg.widgets.iter_mut() {
                if w.width > MAX_WIDGET_SIZE || w.height > MAX_WIDGET_SIZE || w.width < 80.0 || w.height < 60.0 {
                    let d = defaults.iter().find(|d| d.kind == w.kind);
                    w.width = d.map_or(260.0, |d| d.width);
                    w.height = d.map_or(220.0, |d| d.height);
                }
            }
            (cfg, false)
        }
        Err(_) => {
            let cfg = Config::default();
            if let Err(e) = save(app, &cfg) {
                eprintln!("não foi possível criar config.json: {e}");
            }
            (cfg, true)
        }
    }
}

pub fn save(app: &AppHandle, cfg: &Config) -> std::io::Result<()> {
    let dir = dir(app);
    fs::create_dir_all(&dir)?;
    let text = serde_json::to_string_pretty(cfg).expect("config serializável");
    fs::write(dir.join("config.json"), text)
}
