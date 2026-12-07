// Roda "tauri android <args>" com o ambiente certo no Windows.
// O linker do NDK não aceita acentos no caminho ("Programação"), então a compilação do Rust
// vai para uma pasta sem acento (CARGO_TARGET_DIR). O código continua no lugar.
import { spawn } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";

const env = { ...process.env };
const sdk = env.ANDROID_HOME || join(env.LOCALAPPDATA || "", "Android", "Sdk");
env.ANDROID_HOME = sdk;
if (!env.NDK_HOME && existsSync(join(sdk, "ndk"))) {
  const v = readdirSync(join(sdk, "ndk")).sort().pop();
  if (v) env.NDK_HOME = join(sdk, "ndk", v);
}
const jbr = "C:/Program Files/Android/Android Studio/jbr";
if (!env.JAVA_HOME && existsSync(jbr)) env.JAVA_HOME = jbr;
const cargoBin = join(env.USERPROFILE || "", ".cargo", "bin");
if (existsSync(cargoBin) && !(env.PATH || "").includes(cargoBin)) env.PATH = `${cargoBin};${env.PATH}`;
env.CARGO_TARGET_DIR ||= "C:/dev/fluvia-target"; // barras normais: algumas ferramentas comem a contrabarra

const child = spawn("npx", ["tauri", "android", ...process.argv.slice(2)], { stdio: "inherit", env, shell: true });
child.on("exit", (code) => process.exit(code ?? 1));
