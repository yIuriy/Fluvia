# Desenvolvimento

## Pré-requisitos (Windows)

1. **Node.js** 18 ou mais novo.
2. **Rust:**
   ```powershell
   winget install Rustlang.Rustup
   ```
3. **C++ Build Tools (MSVC)**, exigidas pelo Rust no Windows:
   ```powershell
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
4. **WebView2:** já vem no Windows 11.

Depois de instalar o Rust, abra um terminal novo para o `cargo` entrar no PATH. O script `dev.ps1` faz isso sozinho.

## Rodar

```powershell
npm install
npm run tauri dev
```

Ou `powershell -ExecutionPolicy Bypass -File .\dev.ps1`.

O primeiro build compila todas as dependências Rust e leva alguns minutos; os seguintes são rápidos. Mudanças no frontend recarregam sozinhas; mudanças no Rust recompilam e reiniciam o app.

Como o app aceita uma instância só, feche a versão instalada antes de rodar em modo de desenvolvimento.

## Gerar instaladores

```powershell
npm run tauri build
```

Saída em `src-tauri/target/release/bundle/`:

- `nsis/Fluvia_<versão>_x64-setup.exe`: instala só para o usuário atual, sem administrador.
- `msi/Fluvia_<versão>_x64_pt-BR.msi`: instala para todos os usuários.

O perfil de release otimiza para tamanho (`opt-level = "s"`, LTO, `strip`). Os instaladores não são assinados.

## Android

Pré-requisitos: Android Studio (SDK, NDK e o JDK que vem com ele em `C:\Program Files\Android\Android Studio\jbr`) e os alvos Rust do Android (`rustup target add aarch64-linux-android`).

```powershell
npm run android:apk       # APK de depuração
npm run android:release   # APK de release, assinado
npm run android:dev       # roda no celular conectado por USB, com recarga do frontend
```

O script `scripts/android.mjs` acha o SDK, o NDK e o JDK sozinho e compila o Rust em `C:/dev/fluvia-target`: o linker do NDK não aceita acentos no caminho (como "Programação"). O APK sai em `src-tauri/gen/android/app/build/outputs/apk/universal/release/`.

**Assinatura:** `src-tauri/gen/android/keystore.properties` (fora do git) aponta para a chave (`.jks`), guardada fora do projeto. Sem ele, o APK de release sai sem assinatura e não instala. **Faça backup da chave e da senha:** sem elas, quem instalou o app precisa desinstalar para receber atualizações.

**Widgets de tela inicial (Android):** são nativos, em Kotlin, em `src-tauri/gen/android/app/src/main/java/com/appclima/desktop/`:
- `WidgetData.kt` lê o `config.json` do app (na pasta de dados do Android) e busca Open-Meteo (atual + 7 dias) e ANA; `StationData.kt` busca a estação (Defesa Civil RS, com as consultas GraphQL copiadas em `res/raw/`, ou METAR); `RadarWidget.fetch` baixa os tiles do radar e do mapa base para o cache.
- Um provider por widget (`FluviaWidget`, `WeekWidget`, `RiverWidget`, `StationWidget`, `RadarWidget`), desenhando com `RemoteViews` (`res/layout/*_widget.xml`); `Widgets.kt` lista os tipos e aplica fundo e toque; `Charts.kt` desenha os gráficos num `Bitmap`.
- `WidgetWork.kt` agenda a atualização no WorkManager (30 min); estação e radar só são buscados se o widget estiver na tela.
- Se as consultas em `src-tauri/src/defesacivil/*.graphql` mudarem, copie-as também para `res/raw/dc_tags.graphql` e `dc_historic.graphql`. O `proguard-widget.pro` impede o R8 de remover classes que o WorkManager cria por reflexão: sem ele, o app inteiro cai ao iniciar no build de release.

**Avisos com o app fechado (Android):** `AlertWork.kt` agenda a verificação no WorkManager (30 min) e mostra as notificações. As regras são em Rust (`src-tauri/src/avisos.rs`, as mesmas do PC), chamadas por JNI (`Background.check`) sem abrir a tela. `cargo test --lib -- --ignored --nocapture verificacao` roda a verificação completa no PC, com as fontes reais.

No código, o que só existe no PC (bandeja, widgets de área de trabalho, iniciar com o sistema, instância única) fica sob `#[cfg(desktop)]`; o celular tem a janela principal e a localização pelo GPS (`tauri-plugin-geolocation`). No frontend, a classe `mobile` no `<html>` ajusta o layout.

## Depurar os WebViews

Defina a variável abaixo antes de iniciar o app e acesse `http://127.0.0.1:9222` (ou `edge://inspect`):

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --renderer-process-limit=1 --process-per-site --remote-debugging-port=9222"
```

A variável substitui os argumentos que o app passa ao WebView2, por isso repete os de `BROWSER_ARGS` (`src-tauri/src/lib.rs`) antes da porta.

Cada widget e a janela principal aparecem como páginas separadas. Não deixe essa porta aberta no uso normal.

## Ícone

O ícone fonte é `app-icon.png` (1024×1024), da identidade "Pampa": céu, sol de terra no horizonte, campo e o rio. Para regenerar os ícones:

```powershell
npx tauri icon app-icon.png
```
