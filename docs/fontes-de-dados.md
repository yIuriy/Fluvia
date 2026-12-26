# Fontes de dados

Todas são públicas e gratuitas, sem cadastro nem chave de API.

| Informação | Fonte | Atualização |
| --- | --- | --- |
| Condições atuais e previsão | [Open-Meteo](https://open-meteo.com) (modelo numérico) | a cada `refresh_minutes` |
| Busca de cidades | Open-Meteo Geocoding | sob demanda |
| Nível do rio | [ANA – telemetria](https://www.snirh.gov.br/hidrotelemetria/) (`telemetriaws1.ana.gov.br/ServiceANA.asmx`) | a cada `refresh_minutes` |
| Radar | [RainViewer](https://www.rainviewer.com/api.html) | a cada `refresh_minutes` |
| Infravermelho, nuvens e umidade do solo | [NASA GIBS](https://nasa-gibs.github.io/gibs-api-docs/) (GOES-East e SMAP) | ao abrir o mapa |
| Mapa de temperatura | Open-Meteo | ao abrir o mapa, uma vez por hora |
| Mapa base, fronteiras e cidades | Esri World Gray Canvas e World Boundaries and Places | – |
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
- A lista da Defesa Civil é nacional e tem ~19 MB por consulta (~900 MB por dia com o PC ligado 24 h). Por isso pausa quando o Windows marca a conexão como limitada, no celular só é consultada no Wi-Fi e a cada 3 h, e pode ser desligada. A lista não fica gravada no disco; no celular, só os alertas do seu município.
- No celular, com o app fechado, o INMET (~770 KB) é consultado a cada 1 h no Wi-Fi e a cada 3 h nos dados móveis; o CEMADEN e o rio, a cada 30 min.
- Um alerta da Defesa Civil vale se citar o município ou se o ponto do local estiver dentro da área. Muitos cobrem só parte do município (ex.: a margem do rio), mas aparecem para o município todo, por segurança.

### ANA (nível do rio e chuva)

- Leituras a cada 15 min; nível em **cm** na régua da estação; chuva em mm por intervalo; hora de Brasília.
- A lista de estações (~4 MB de XML) é baixada na primeira busca e fica em cache por 7 dias (`estacoes_ana_v2.json`).
- Nem toda estação transmite sempre: a escolha automática testa as mais próximas até achar uma com leituras recentes.
- Códigos que começam com `0` são estações só de chuva (pluviométricas).

### Mapas de satélite (NASA GIBS)

- A última imagem disponível vem do `DescribeDomains` de cada camada; as imagens são tiles WMTS em Web Mercator, sem chave.
- GOES-East: a cada 10 min, com 35 a 70 min de atraso, e só cobre as Américas. SMAP L4: diária, com uns 3 dias de atraso.
- A resposta proíbe cache no navegador; o Painel guarda na memória as imagens já baixadas enquanto a janela está aberta.
- O valor sob o mouse vem da cor do pixel, desfeita pela tabela oficial de cores: erro de até 0,6 °C no infravermelho e 1 ponto na umidade. No radar, vale a tabela "Universal Blue" da RainViewer.
- Ficaram de fora: temperatura do solo por satélite (não enxerga através das nuvens) e áreas alagadas (em dia nublado aparece vazio mesmo com enchente).

### Mapa de temperatura (Open-Meteo)

- Malha de pontos a cada ~70 km em volta do local; o valor entre os pontos é interpolado na tela. Expandir o mapa busca só os pontos que faltam, até 2000 por hora: a Open-Meteo conta cada ponto como uma consulta.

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
