# Arquitetura

O Fluvia é um app [Tauri v2](https://tauri.app): um processo Rust cuida da bandeja, das janelas, das requisições e do `config.json`, e cada janela é um WebView2 com HTML/CSS/JS.

```
┌────────────────────────── processo Rust (src-tauri) ──────────────────────────┐
│ bandeja · janelas · config.json · laço de atualização · requisições HTTP      │
│   weather.rs  river.rs  defesacivil.rs  metar.rs  geo.rs                      │
└──────────────┬─────────────────────────────────────────────┬──────────────────┘
       eventos │ weather-updated, river-updated,             │ comandos (invoke)
               │ radar-updated, config-updated               │ get_config, station_data…
   ┌───────────▼─────────┐   ┌──────────────────┐   ┌───────▼───────────────┐
   │ widget-temp         │   │ widget-river …   │   │ main (Painel/Estação/ │
   │ (janela transparente)│   │                  │   │ Configurações)        │
   └─────────────────────┘   └──────────────────┘   └───────────────────────┘
```

## Backend (`src-tauri/src/`)

| Arquivo | Responsabilidade |
| --- | --- |
| `lib.rs` | Inicialização, bandeja, criação das janelas, comandos chamados pelo frontend, laço de atualização, localização e estação automáticas |
| `config.rs` | Estrutura e leitura/gravação do `config.json` (campos desconhecidos dos widgets são preservados) |
| `maps.rs` | Mapas do Painel: última imagem das camadas da NASA e malha de temperatura |
| `weather.rs` | Open-Meteo (previsão, geocoding) e lista de quadros do RainViewer |
| `river.rs` | ANA: lista de estações (com cache em disco), nível e chuva, estação mais próxima com dados |
| `defesacivil.rs` | Defesa Civil RS: GraphQL com as consultas exatas em `defesacivil/*.graphql` |
| `metar.rs` | aviationweather.gov: aeroporto mais próximo que reporta e seus boletins |
| `alerts.rs` | Alertas do INMET, do CEMADEN, da Defesa Civil e das cotas do rio; decide o que notificar. O que já foi notificado fica em `alertas_notificados.json` |
| `geo.rs` | Localização: `Windows.Devices.Geolocation`, com IP como alternativa, e nome do local pelo Nominatim |

### PC e celular

O mesmo código gera o app de Windows e o de Android. O que só existe no PC fica sob `#[cfg(desktop)]` no Rust: bandeja, widgets de área de trabalho, iniciar com o sistema, instância única e a localização do Windows. No celular (`#[cfg(mobile)]`), a única janela é a principal, criada na inicialização, e a localização vem do GPS (`tauri-plugin-geolocation`, com permissão do usuário). No frontend, `main.js` põe a classe `mobile` no `<html>`; o CSS ajusta o layout e as Configurações escondem as opções que são só do PC.

### Janelas

- **Widgets** (`widget-<id>`): sem borda, transparentes, fora da barra de tarefas. Os presos à área de trabalho ficam "sempre atrás" e têm o Progman (a área de trabalho) como janela dona, o que os mantém visíveis com Win+D.
- **Principal** (`main`): criada sob demanda e destruída ao fechar. O app continua vivo na bandeja sem janelas.
- **Instância única:** `tauri-plugin-single-instance` encaminha uma segunda execução para a primeira.
- **Um processo de renderização:** todas as janelas são criadas com os mesmos argumentos do WebView2 (`BROWSER_ARGS` em `lib.rs`), que incluem `--renderer-process-limit=1 --process-per-site`. Assim widgets e janela principal dividem um único renderer, em vez de um por janela. Com 4 widgets e a janela principal abertos, o uso caiu de ~356 MB para ~256 MB (memória privada somada). O preço: se o renderer travar, todas as janelas travam juntas. O WebView2 exige que todas as janelas do mesmo ambiente usem os mesmos argumentos.

### Atualização

Um laço assíncrono atualiza clima, rio e radar a cada `refresh_minutes`, guarda o resultado em memória e emite eventos para as janelas. A cada 6 h também detecta a localização. A aba Estação busca os dados só quando é aberta. O widget de estação entra no laço (últimas 24 h) apenas se estiver ativo. Os aeroportos e estações escolhidos ficam em cache por local.

## Frontend (`src/`)

Sem framework: módulos JS que geram HTML a partir dos dados.

| Arquivo | Responsabilidade |
| --- | --- |
| `main.js` | Ponto de entrada; pelo rótulo da janela decide se é widget ou a janela principal |
| `widgets.js` | Renderizadores dos widgets de texto e gráfico; os de mapa usam `maps.js` e o de alertas, `alerts.js` |
| `maps.js`, `map-math.js` | Mapas do Painel e dos widgets (expandir, valor sob o mouse); contas de tiles, cores e interpolação (testadas) |
| `credits.js` | Seção "Fontes e créditos" de Configurações |
| `chart.js` | Gráficos SVG com eixos (linhas e barras) e tooltip com o valor exato sob o mouse |
| `app.js` | Janela principal: abas, painel, seletor de período do rio |
| `alerts.js` | Alertas: faixa no topo do Painel e widget |
| `alert-groups.js` | Junta alertas do mesmo perigo (testes: `npm test`) |
| `station.js` | Aba Estação (Defesa Civil ou METAR + ANA) |
| `settings.js` | Aba Configurações |
| `*.css` | Estilos da janela principal, do radar e do botão × |
| `public/themes/` | Temas dos widgets |

A janela principal é carregada com `import()` dinâmico: os widgets não baixam o código das abas.
