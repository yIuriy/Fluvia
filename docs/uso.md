# Uso

## No celular (Android)

O app abre direto na janela principal, com as abas **Painel**, **Estação** e **Configurações** descritas abaixo. Diferenças em relação ao PC:

- Não há widgets de área de trabalho, bandeja nem "iniciar com o sistema".
- **Widgets de tela inicial:** segure o dedo num espaço vazio da tela inicial › **Widgets** › **Fluvia**. São cinco, cada um redimensionável:
  - **Resumo** (4×1): temperatura, condição e nível do rio com tendência das últimas 6 h.
  - **Semana** (4×2): previsão de 3 a 7 dias, conforme a largura, com chance de chuva a partir de 20%.
  - **Rio** (4×2): nível, tendência, alerta/inundação e gráfico das últimas 48 h com as cotas.
  - **Estação** (4×2): estação da Defesa Civil RS mais próxima (ou aeroporto): temperatura, máx./mín., umidade, vento, chuva, pressão e gráfico de 24 h.
  - **Radar** (3×3): chuva da RainViewer sobre o mapa, centrado no local.

  Atualizam a cada 30 min, mesmo com o app fechado, e ao sair do app; só buscam os dados dos widgets que estão na tela. A opacidade do fundo fica em **Configurações › Widget da tela inicial**. Tocar num widget abre o app.
- A localização automática usa o GPS; o Android pede permissão na primeira vez. Sem permissão, o app usa a cidade aproximada pela internet.
- Os dados atualizam enquanto o app está aberto (o Android encerra apps fechados).
- Nos gráficos, toque ou arraste o dedo na horizontal para ver hora e valor; arrastar na vertical rola a tela.

## Bandeja do sistema

O Fluvia fica no ícone da bandeja (perto do relógio). Menu:

| Item | O que faz |
| --- | --- |
| Abrir Fluvia | Abre a janela principal na aba Painel |
| Configurações… | Abre a janela principal na aba Configurações |
| Atualizar agora | Busca todos os dados de novo |
| Mostrar/ocultar widgets | Esconde todos os widgets ou mostra os ocultos |
| Recarregar config.json | Relê o arquivo depois de editá-lo à mão |
| Abrir pasta de configuração | Abre `%APPDATA%\com.appclima.desktop\` |
| Sair | Salva posições e fecha |

Só uma cópia do app roda por vez: abrir de novo apenas mostra a janela da que já está aberta.

## Widgets

- **Mover:** clique e arraste em qualquer ponto. A posição é salva ao sair.
- **Tamanho:** arraste a borda lateral para mudar a largura. A altura se ajusta sozinha ao conteúdo (ex.: mais dias de previsão deixam o widget mais alto). Widgets não maximizam.
- **Remover:** passe o mouse e clique no **×** do canto. Para trazer de volta: Configurações › Widgets › Ativo.
- **Abrir o painel:** clique direito em qualquer widget.
- Por padrão ficam presos à área de trabalho (atrás das janelas) e continuam visíveis com Win+D. Para deixar um widget por cima das janelas, marque **Sempre por cima** nas configurações.

Tipos:

| Widget | Mostra |
| --- | --- |
| Temperatura agora | Temperatura, condição, sensação térmica, umidade e vento |
| Previsão | Máxima, mínima e chance de chuva dos próximos dias (1 a 7) |
| Nível do rio | Nível atual, tendência das últimas 6 h, gráfico e selo de alerta/inundação |
| Estação meteorológica | Temperatura medida na estação mais próxima, sensação, umidade, vento, pressão, chuva em 24 h e gráfico de 24 h (vem desligado) |
| Radar | Última imagem de radar num raio de ~150 km (vem desligado) |

Nos mini-gráficos dos widgets (rio e estação), passe o mouse para ver a hora e o valor exato.

## Janela principal

A janela é criada só quando aberta e destruída ao fechar, para não ocupar memória.

Em qualquer gráfico do Painel ou da Estação, passe o mouse para ver a hora e o valor exato de cada série naquele ponto.

### Painel

As mesmas informações dos widgets, maiores:

- **Rio:** botões **24 h · 48 h · 7 dias · 30 dias** escolhem o período do gráfico (vale também para o widget). Mostra mínima, máxima e variação no período e as cotas de alerta/inundação tracejadas, se configuradas.
- **Radar:** mapa mais largo e botão **▶ Animar últimas 2 h** (quadros a cada 10 min).
- **Previsão:** semana inteira.

### Estação

Dados da estação meteorológica automática mais próxima, buscados só quando a aba é aberta:

- Valores atuais: temperatura (com tendência), sensação térmica, umidade, vento e rajada, pressão, radiação solar, chuva acumulada e cota do rio com status de alarme.
- Resumo de hoje e do período (24 h, 48 h ou 7 dias): médias, extremos com horário, chuva total, rajada máxima.
- Gráficos de temperatura, umidade, chuva, pressão, vento e nível do rio.

No Rio Grande do Sul usa a rede da Defesa Civil; fora dela, o aeroporto mais próximo. Detalhes em [fontes de dados](fontes-de-dados.md).

### Configurações

- **Local:** detectar automaticamente (Windows ou IP) ou buscar uma cidade pelo nome. Escolher à mão desliga a detecção.
- **Rio:** usar automaticamente a estação mais próxima que esteja transmitindo (até 100 km) ou escolher numa lista. Opcional: cotas de alerta e de inundação em cm, divulgadas pelo SGB (sistema SACE) e pela Defesa Civil.
- **Widgets:** ativo, sempre por cima, dias da previsão.
- **Geral:** tema, intervalo de atualização e iniciar com o Windows.

Na primeira execução esta aba abre sozinha.
