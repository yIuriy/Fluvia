# Fontes de dados

Todas são públicas e gratuitas, sem cadastro nem chave de API.

| Informação | Fonte | Atualização |
| --- | --- | --- |
| Condições atuais e previsão | [Open-Meteo](https://open-meteo.com) (modelo numérico) | a cada `refresh_minutes` |
| Busca de cidades | Open-Meteo Geocoding | sob demanda |
| Nível do rio | [ANA – telemetria](https://www.snirh.gov.br/hidrotelemetria/) (`telemetriaws1.ana.gov.br/ServiceANA.asmx`) | a cada `refresh_minutes` |
| Radar | [RainViewer](https://www.rainviewer.com/api.html) | a cada `refresh_minutes` |
| Mapa base do radar | Esri World Gray Canvas | – |
| Estação meteorológica (RS) | [Rede Hidrometeorológica da Defesa Civil RS](https://redehidrometeorologica.defesacivil.rs.gov.br/) | ao abrir a aba Estação |
| Estação meteorológica (fora do RS) | METAR via [aviationweather.gov](https://aviationweather.gov/data/api/) + chuva da ANA | ao abrir a aba Estação |
| Localização automática | Serviço de localização do Windows; se indisponível, [ipwho.is](https://ipwhois.io) (IP) | ao iniciar e a cada 6 h |
| Nome do local | [Nominatim / OpenStreetMap](https://nominatim.org) | junto com a localização |
| Avisos meteorológicos | [INMET](https://avisos.inmet.gov.br) (`apiprevmet3.inmet.gov.br/avisos/ativos`) | a cada 30 min |
| Risco de inundação e deslizamento | [CEMADEN](https://painelalertas.cemaden.gov.br) (`wsAlertas2`) | a cada 30 min |
| Alertas da Defesa Civil (só no PC) | [IDAP](https://idapfile.mdr.gov.br/idap/api/rss/cap), formato CAP | a cada 30 min |
| Código IBGE do município | Nominatim (`IBGE:GEOCODIGO`) | quando o local muda |

## Detalhes e limitações

### Alertas (INMET, CEMADEN e Defesa Civil)

- São as APIs que os próprios sites usam, sem documentação nem garantia: podem mudar sem aviso. Resposta fora do formato aparece como "não foi possível verificar", nunca como "sem alertas".
- INMET e CEMADEN são filtrados pelo código IBGE do município. O CEMADEN monitora só parte dos municípios do país.
- O CEMADEN não informa até quando o alerta vale: ele fica em vigor enquanto estiver na lista.
- Se uma fonte cair, os alertas já obtidos dela continuam na tela por até 6 h, com o aviso da falha.
- A lista da Defesa Civil é nacional e tem ~19 MB por consulta (~900 MB por dia com o PC ligado 24 h). Por isso fica fora do celular, pausa quando o Windows marca a conexão como limitada e pode ser desligada. Nada disso fica gravado no disco.
- Um alerta da Defesa Civil vale se citar o município ou se o ponto do local estiver dentro da área. Muitos cobrem só parte do município (ex.: a margem do rio), mas aparecem para o município todo, por segurança.

### ANA (nível do rio e chuva)

- Leituras a cada 15 min; nível em **cm** na régua da estação; chuva em mm por intervalo; hora de Brasília.
- A lista de estações (~4 MB de XML) é baixada na primeira busca e fica em cache por 7 dias (`estacoes_ana_v2.json`).
- Nem toda estação transmite sempre: a escolha automática testa as mais próximas até achar uma com leituras recentes.
- Códigos que começam com `0` são estações só de chuva (pluviométricas).

### Radar (RainViewer)

- Zoom máximo 7 (~270 km por tile no RS): mostra chuva chegando, não detalhe de bairro.
- Quadros a cada 10 min das últimas ~2 h. A cobertura depende dos radares que a RainViewer recebe.

### Defesa Civil RS

- ~130 estações automáticas, dados a cada ~5 min: temperatura, sensação térmica, umidade, pressão, vento (km/h), radiação solar (W/m²), chuva (mm) e nível do rio.
- O nível do rio aqui é a **cota em metros** (altitude da superfície da água), diferente da régua da ANA. Os dois sobem e descem juntos, mas os números não se comparam.
- Status do alarme do rio: 0 normalidade, 1 atenção, 2 alerta, 3 inundação.
- A API GraphQL só aceita o **texto exato** das consultas `Tags_data` e `Historic` usadas pelo site. Elas estão em `src-tauri/src/defesacivil/*.graphql`. Se o site mudar essas consultas, a API passa a recusar as do app e a aba Estação cai para o METAR; para corrigir, copie o texto novo do código do site para esses arquivos.
- Usada quando há uma estação ativa a até 80 km.

### METAR (fora do alcance da Defesa Civil)

- Boletins horários de aeroportos: temperatura, ponto de orvalho, vento (convertido de nós para km/h), pressão, visibilidade e nuvens. A umidade é calculada pela fórmula de Magnus.
- Aeroportos pequenos às vezes não reportam: o app usa o mais próximo que mandou boletim nas últimas 3 h. Pode estar longe (no oeste do RS, ~130 km).
- Histórico de cerca de 7 dias.

### INMET

As estações automáticas do INMET seriam uma ótima fonte, mas os dados delas exigem um token pedido por e-mail ao INMET. Por isso não são usadas.

### Localização

- O serviço do Windows exige **Configurações › Privacidade e segurança › Localização** ligado para apps da área de trabalho.
- A alternativa por IP indica só a cidade aproximada e envia o IP ao ipwho.is.
- A detecção pode ser desligada nas configurações.

### Previsão (Open-Meteo)

Vem de modelos numéricos, não de estações: a temperatura "agora" pode diferir da estação mais próxima.
