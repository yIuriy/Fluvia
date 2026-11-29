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

- `nsis/AppClima_<versão>_x64-setup.exe`: instala só para o usuário atual, sem administrador.
- `msi/AppClima_<versão>_x64_pt-BR.msi`: instala para todos os usuários.

O perfil de release otimiza para tamanho (`opt-level = "s"`, LTO, `strip`). Os instaladores não são assinados.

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
