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
- O Painel atualiza enquanto o app está aberto. Com ele fechado, só os widgets e a verificação de alertas (veja **Alertas**) continuam.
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
| Alertas | Os perigos graves em destaque, com o começo do texto; os outros, uma linha cada (vem desligado) |
| Mapa: infravermelho, nuvens, temperatura do solo, umidade do solo | Um widget por mapa, com a mesma imagem do Painel (vêm desligados) |

Nos mini-gráficos dos widgets (rio e estação), passe o mouse para ver a hora e o valor exato. Nos mapas, o mouse mostra o valor e a distância do ponto.

## Janela principal

A janela é criada só quando aberta e destruída ao fechar, para não ocupar memória.

### Alertas

O topo do Painel mostra os avisos do INMET (tempestade, chuva, calor, baixa umidade), do CEMADEN (inundação, deslizamento) e da Defesa Civil (no celular, só no Wi-Fi), para o seu município, dos mais graves aos mais leves. Cada alerta tem seu cartão, com a cor da gravidade: amarelo, laranja ou vermelho. Todo perigo grave fica sempre visível; os alertas repetidos do mesmo perigo e os de atenção ficam em **Mais N alertas**. As cotas do rio, se preenchidas nas Configurações, também geram alerta.

No PC, o Windows notifica cada alerta uma vez, e de novo só se ele piorar. A gravidade mínima fica em **Configurações › Alertas** (padrão: Perigo). A verificação roda ao iniciar e a cada 30 min, com a janela aberta ou só com o Fluvia na bandeja; para não perder avisos, ligue **Iniciar com o Windows**. O modo Não perturbe do Windows pode esconder a notificação, mas o alerta continua no Painel.

Quando o rio sobe rápido (padrão: 30 cm em 6 h, ajustável nas Configurações), também chega um aviso, e outro a cada novo tanto igual. Se a estação passa mais de 6 h sem leitura, o Fluvia avisa uma vez que não consegue acompanhar o nível.

No Android as notificações chegam com o app fechado. É preciso tocar em **Ativar avisos com o app fechado** no Painel e aceitar a permissão. A verificação roda a cada 30 min, mas o Android pode atrasá-la por horas com o celular parado; deixar a bateria do Fluvia como **Sem restrições** ajuda. Com a economia de energia ligada, isso é obrigatório: sem essa opção o Android corta a internet do app fechado e nenhum aviso chega (o Painel mostra quando isso acontece). Os alertas da Defesa Civil só são consultados no Wi-Fi, a cada 3 h. Dá também para deixar o nível do rio fixo nas notificações, sem som. **Testar notificação**, nas Configurações, confere se está tudo liberado.

**Não substitui os avisos oficiais:** envie seu CEP por SMS para 40199 e receba os alertas da Defesa Civil no celular.

Em qualquer gráfico do Painel ou da Estação, passe o mouse para ver a hora e o valor exato de cada série naquele ponto.

### Painel

Um resumo do que importa agora, abaixo dos alertas:

Em tela cheia, o mapa ocupa a metade direita e mostra uma região maior, e o gráfico do rio cresce e ganha datas embaixo. As abas Estação e Configurações também se dividem em colunas.

- **Clima:** temperatura de agora e a previsão da semana no mesmo cartão. A chance de chuva aparece a partir de 20%.
- **Rio:** nível, tendência das últimas 6 h e gráfico. A lista no canto escolhe o período: 24 h, 48 h, 7 dias ou 30 dias (vale também para o widget). Mostra a mínima e a máxima do período e as cotas de alerta/inundação tracejadas, se configuradas.
- **Mapa:** os botões trocam o que aparece em volta do local. Cada mapa só é baixado quando aberto, e a hora da imagem fica no canto. **⤢ Expandir** ocupa a janela toda e mostra uma região maior; Esc fecha. Com a janela estreita, a escolha do mapa vira uma lista. Passe o mouse para ver o valor e a distância de qualquer ponto.
  - **Radar:** chuva, de garoa a muito forte. "Sem chuva no radar" também aparece onde nenhum radar alcança. **▶ Animar 2 h** passa os quadros das últimas 2 h, um a cada 10 min.
  - **Infravermelho:** temperatura do topo das nuvens, a cada 10 min e com cerca de 1 h de atraso. Verde, amarelo e vermelho são nuvens altas e frias, típicas de tempestade; cinza é nuvem baixa ou céu limpo.
  - **Nuvens:** imagem do satélite em cor real; à noite, uma composição com as luzes das cidades.
  - **Temperatura:** do solo ou do ar, de agora até 24 h à frente. Vem de um modelo, não de medição: serve para ver a região, não a rua.
  - **Umidade do solo:** quanto dos 5 cm de cima do solo é água. É diária, com uns 3 dias de atraso.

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
- **Fontes e créditos:** de onde vem cada dado, com links, e o código no GitHub.
- **Geral:** tema, intervalo de atualização e iniciar com o Windows.

Na primeira execução esta aba abre sozinha.
