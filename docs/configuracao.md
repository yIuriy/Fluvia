# Configuração

Tudo fica em `%APPDATA%\com.appclima.desktop\` (menu da bandeja › **Abrir pasta de configuração**). A pasta mantém o nome antigo do app (AppClima) para quem atualiza da v0.1 não perder a configuração. A aba Configurações cobre o uso comum; os arquivos abaixo permitem ir além. Depois de editar à mão, use **Recarregar config.json** na bandeja.

## config.json

```json
{
  "location": { "name": "Porto Alegre", "lat": -30.03, "lon": -51.23 },
  "auto_location": true,
  "auto_station": true,
  "river_hours": 48,
  "alerts_enabled": true,
  "alerts_civil_defense": true,
  "alerts_notify_level": 2,
  "refresh_minutes": 30,
  "theme": "padrao",
  "autostart": false,
  "river": {
    "code": "87450020",
    "name": "USINA DO GASÔMETRO",
    "river": "RIO GUAÍBA",
    "alert_cm": null,
    "flood_cm": null
  },
  "widgets": [
    { "id": "temp", "kind": "temperature", "enabled": true, "x": 40, "y": 40, "width": 240, "height": 150, "always_on_top": false },
    { "id": "forecast", "kind": "forecast", "enabled": true, "x": 40, "y": 210, "width": 240, "height": 220, "always_on_top": false, "days": 5 },
    { "id": "river", "kind": "river", "enabled": true, "x": 40, "y": 450, "width": 240, "height": 170, "always_on_top": false },
    { "id": "station", "kind": "station", "enabled": false, "x": 300, "y": 290, "width": 260, "height": 210, "always_on_top": false },
    { "id": "radar", "kind": "radar", "enabled": false, "x": 300, "y": 40, "width": 280, "height": 230, "always_on_top": false },
    { "id": "alerts", "kind": "alerts", "enabled": false, "x": 300, "y": 520, "width": 280, "height": 180, "always_on_top": false },
    { "id": "map-ir", "kind": "map", "layer": "ir", "enabled": false, "x": 600, "y": 40, "width": 280, "height": 290, "always_on_top": false }
  ]
}
```

| Campo | Descrição |
| --- | --- |
| `location` | Local usado para clima, radar e estações |
| `auto_location` | Detecta o local ao iniciar e a cada 6 h; só troca se mudou mais de 5 km |
| `auto_station` | Escolhe a estação de nível mais próxima (até 100 km) que esteja transmitindo |
| `river_hours` | Período do gráfico do rio, em horas (6 a 720) |
| `alerts_enabled` | Verifica alertas do INMET e do CEMADEN a cada 30 min |
| `alerts_civil_defense` | Inclui os alertas da Defesa Civil (~20 MB por consulta; no celular, só no Wi-Fi) |
| `alerts_notify_level` | Gravidade mínima para notificar: 1 atenção, 2 perigo, 3 grande perigo, 0 não notifica |
| `river_rise_cm` | Avisa quando o rio sobe isto, em cm, em 6 h (5 a 500; `null` desliga) |
| `river_status` | Android: notificação fixa e silenciosa com o nível do rio |
| `refresh_minutes` | Intervalo de atualização (mínimo 5) |
| `theme` | Arquivo em `public/themes/` sem `.css`: `padrao` (Pampa escuro), `claro` (Pampa claro), `classico` (visual da v0.1) |
| `autostart` | Inicia junto com o Windows |
| `river` | Estação da ANA (código só com dígitos) e cotas opcionais em cm |
| `widgets` | Uma janela por item; dá para repetir o mesmo `kind` com outro `id` |

Campos extras de um widget são repassados ao frontend. Exemplos: `days` (previsão); `layer` (mapa: `ir`, `clouds`, `temp` ou `soil`); `view` e `map_style` (radar e mapas, ver `src/maps.js`).

Widgets novos de versões futuras entram desligados em configs antigos.

## Temas

Os temas são arquivos CSS em `public/themes/`. Para criar um, copie `padrao.css` e mude as variáveis:

```css
:root {
  --bg: rgba(30, 42, 56, 0.82);   /* fundo do cartão */
  --fg: #f3eedf;                  /* texto */
  --muted: rgba(243, 238, 223, 0.62);
  --accent: #e0a75e;              /* títulos, pino do radar */
  --chart: #8cc3e3;               /* linhas dos gráficos */
  --radius: 20px;
  --pad: 15px;
  --font: "Inter Variable", "Segoe UI", system-ui, sans-serif;
  --font-display: "Bricolage Grotesque Variable", "Segoe UI", sans-serif;  /* títulos e números */
  --temp-size: 46px;
  --warn: #e67819;                /* alerta do rio */
  --danger: #e20228;              /* inundação */
}
```

As fontes Inter e Bricolage Grotesque vêm empacotadas no app (`@fontsource`), sem depender de internet. As cores de alerta seguem a escala da Defesa Civil RS; evite trocá-las por tons parecidos com o destaque.

Temas embutidos exigem recompilar. Para mudar o visual sem compilar, use o `custom.css`.

## custom.css

Crie `custom.css` na pasta de configuração. Ele é aplicado por cima do tema em todos os widgets:

```css
:root { --bg: rgba(0, 40, 30, 0.8); --accent: #7fffd4; --temp-size: 60px; }
.widget-forecast .day { font-weight: 600; }
```

## Widget novo

1. Em `src/widgets.js`, adicione uma função em `renderers` que recebe `{ weather, river, radar, station, config, widget }` e devolve HTML.
2. Adicione um item em `widgets` no `config.json` com `kind` igual ao nome da função.
3. Para aparecer nas configurações, inclua o nome em `KIND_NAMES` em `src/settings.js`.
