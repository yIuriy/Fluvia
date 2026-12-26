# Fluvia

Widgets leves de clima, nível de rio e radar para a área de trabalho do Windows, com dados públicos e gratuitos (Open-Meteo, ANA, Defesa Civil RS, RainViewer, NASA).

**Página do projeto, com vídeo:** https://yiuriy.github.io/Fluvia/

Antes se chamava AppClima (até a v0.1.0).

![Widgets na área de trabalho](site/img/widgets.jpg)

## Recursos

- **Widgets** transparentes presos à área de trabalho: temperatura agora, previsão, nível do rio, estação meteorológica, alertas, radar e outros quatro mapas. Arraste para onde quiser; o × remove.
- **Painel** que resume tudo numa tela: alertas, clima e semana, gráfico do rio de 24 h a 30 dias e mapa da região com radar animado, infravermelho, nuvens, temperatura e umidade do solo, que pode ser expandido e mostra o valor de cada ponto.
- **Estação**: dados da estação meteorológica automática mais próxima (temperatura, umidade, pressão, vento, chuva) com gráficos.
- **Alertas** do INMET, do CEMADEN e da Defesa Civil para o seu município, com notificação do Windows (não substituem os avisos oficiais por SMS).
- **Automático**: detecta sua localização e escolhe a estação de nível de rio mais próxima que esteja transmitindo.
- **Leve**: instalador de ~2,5 MB, fica na bandeja do sistema; todas as janelas dividem um único processo de renderização e a janela principal só existe enquanto está aberta.
- **Gráficos interativos**: passe o mouse para ver a hora e o valor exato.
- **Personalizável**: temas, CSS próprio e `config.json` editável.

![Painel em tela cheia](site/img/painel.jpg)

| Painel | Estação | Configurações |
| --- | --- | --- |
| ![Painel](docs/screenshots/painel.png) | ![Estação](docs/screenshots/estacao.png) | ![Configurações](docs/screenshots/config.png) |

## Instalar

Baixe na página de [Releases](https://github.com/yIuriy/Fluvia/releases/latest).

**Windows:** `Fluvia_x.y.z_x64-setup.exe`, sem precisar de administrador. O instalador não é assinado digitalmente: o Windows SmartScreen vai avisar. Clique em **Mais informações › Executar assim mesmo**. Requer Windows 10/11 (64 bits) com WebView2, que já vem no Windows 11.

**Android:** a versão mais recente é a 0.3.0, sem os alertas e os mapas novos: [`Fluvia_0.3.0_android.apk`](https://github.com/yIuriy/Fluvia/releases/tag/v0.3.0) (Android 7 ou mais novo, celulares 64 bits). Abra o arquivo no celular, permita a instalação pelo app de onde ele veio (Chrome, WhatsApp, Arquivos) e toque em **Instalar**. No celular o app abre direto no Painel, com as abas Estação e Configurações, e tem 5 widgets de tela inicial: resumo (temperatura e rio), previsão da semana, rio com gráfico, estação meteorológica e radar.

## Compilar

```powershell
npm install
npm run tauri dev     # desenvolvimento
npm run tauri build   # gera os instaladores em src-tauri/target/release/bundle/
```

Pré-requisitos e detalhes em [docs/desenvolvimento.md](docs/desenvolvimento.md).

## Documentação

- [Uso](docs/uso.md): bandeja, widgets, painel, abas
- [Configuração](docs/configuracao.md): `config.json`, temas, `custom.css`, widgets novos
- [Fontes de dados](docs/fontes-de-dados.md): de onde vem cada informação e suas limitações
- [Arquitetura](docs/arquitetura.md): como o código está organizado
- [Desenvolvimento](docs/desenvolvimento.md): compilar, depurar, gerar instaladores

## Tecnologia

[Tauri v2](https://tauri.app) (Rust) com frontend em HTML, CSS e JavaScript puro (Vite), sem framework de interface nem biblioteca de gráficos ou mapas.

## Licença

[MIT](LICENSE). Os dados exibidos pertencem às suas fontes (veja [fontes de dados](docs/fontes-de-dados.md)).
