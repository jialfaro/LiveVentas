# Preparación local de LiveVentas

Fecha: 2026-12-16. Raíz verificada:
`/Users/alexis/Documents/proyectos/personal/LiveVentas`.

**Estado vigente T004:** Auth BFF HTTPS, onboarding/idempotencia, cuotas SELLER,
UI y E2E Rust pasan. Nuevo stack vacío probado sin reset del habitual. Ver
[quickstart](../specs/001-foundation/quickstart.md) e [informe T004](../specs/001-foundation/session-t004.md).
Los apartados siguientes conservan evidencias históricas.

**Estado T003:** conectores Rust nativo/Worker, TLS, migración privada con
SHA256, RLS A/B y Data API verificados contra PostgreSQL local real. Certificados
y claves solo en .tools/postgres-tls; no se cambió el llavero del Mac. Comandos y
límites del proxy TLS/pool remoto: [spike PostgreSQL](../spikes/001-postgres/README.md)
y [evidencia T003](../specs/001-foundation/session-t003.md). Auth BFF sigue pendiente.
La CI manual incluye job PostgreSQL local; no se ha ejecutado en GitHub.

**Estado vigente T001/T002:** scaffold ejecutable en apps/api y apps/web, no solo
PoC. Builds release, Clippy, tests nativos/HTTP, componente Leptos en Chrome y
OpenAPI incremental verificados. CI manual preparada sin deploy ni ejecución
GitHub. Comandos en [quickstart](../specs/001-foundation/quickstart.md) y evidencia
en [sesión T001/T002](../specs/001-foundation/session-t001-t002.md).
Herramientas adicionales locales: cargo-audit 0.23.0, wasm-bindgen-cli/runner
0.2.130 y ChromeDriver 159.0.8154.107. Las instrucciones de instalación restantes
conservan contexto histórico; no reinstalar herramientas ya verificadas.

**Actualización posterior del usuario:** `cargo xtask smoke-http` pasa sus seis
comprobaciones en Terminal del Mac: health JSON, errores API JSON con/sin
navegación y raíz/recarga SPA. El fallo de conexión del agente descrito debajo no
invalida esta evidencia. Además, `docker info --format '{{.ServerVersion}}'`
devuelve `28.0.4` en Terminal del usuario: daemon accesible en su Mac.
Supabase CLI 3.6.0 confirmado después mediante versión/ayuda compartidas por el
usuario. Auth/DB/RLS siguen pendientes de pruebas reales.

**Configuración local preparada:** init oficial sin force genera
`supabase/config.jsonc` (CLI v3.6.0); `config validate` devuelve valid=true,
complete=true, remotes=[], sin errores/advertencias. No duplicar en config.toml.
PostgreSQL 17, Auth y bandeja SMTP local; confirmaciones de email activadas,
sin SMTP externo ni servicios opcionales. No se aplicaron migraciones propias.
Para arrancar desde raíz usar `.tools/bin/supabase start --network-id liveventas-foundation-loopback`
y después `cargo xtask check-local-stack`.
Ver [guía local](../supabase/README.md). La ayuda, init y validación se ejecutaron
con permisos ampliados para que el CLI pudiera escribir su telemetría local;
no se cambió HOME ni se desactivaron controles de seguridad.
`cargo xtask doctor` también terminó con código 0 con esos permisos y el entorno
local exportado; el bloqueo histórico de telemetría ya no impide ese inventario.

**Stack iniciado posteriormente por el usuario:** Docker confirma cinco
contenedores de `liveventas-foundation-local`; DB/Auth/gateway/correo healthy,
REST en ejecución. `pg_isready` dentro del contenedor DB devuelve accepting
connections (código 0). No repetir start para este diagnóstico ni resetear.
Esto no verifica Auth funcional, transacciones Rust ni RLS. Los bindings iniciales
0.0.0.0 se corrigieron después con una red bridge dedicada y reinicio sin borrar
volúmenes. API 54321, DB 54322 y correo 54324 ahora publican solo en 127.0.0.1;
`check-local-stack`, tests del harness y Clippy pasan. El volumen DB conserva su
identidad y ruta. La red ya está creada; ver guía local para reproducirla en otro Mac.

**Revisión de arranque actual:** sin instalaciones nuevas. Spec Kit 1.2.2.dev0
genérico OK; setups plan/tasks conservan la spec 001. `cargo xtask check-spikes`,
`cargo clippy --locked -p xtask -- -D warnings` y `cargo xtask build-spikes` pasan.
Exportar primero CARGO_HOME/RUSTUP_HOME/PATH como indica el quickstart; las
herramientas Rust no están en el PATH inicial de esta sesión.
Docker CLI existe pero el sandbox deniega el socket: no se puede concluir que
el daemon esté apagado. Supabase CLI no permite verificar su versión por fallo de
telemetría fuera del sandbox. `smoke-http` devuelve conexión rechazada; no hay
servidor comprobado por el agente. Ver [informe actual](../specs/001-foundation/validation-report.md).

Para Wrangler, `WRANGLER_LOG_PATH="$PWD/.tools/logs/001-local.log"` mantiene sus
logs en el proyecto y `WRANGLER_SEND_METRICS=false` desactiva métricas. Su consulta
de versión pasa así sin intentar escribir en preferencias globales. No se cambia
HOME ni se modifica el entorno global del usuario. La instalación del resto de
esta guía es histórica; no repetirla si las herramientas ya están presentes.

**Estado actual:** Git local inicializado en 001-foundation, herramientas locales
y lockfiles presentes. Rust/Cargo 1.100.1, Rustup 1.29.3, Trunk 0.22.2 y
worker-build 0.9.0 comprobados. Los PoC web/worker pasan check/clippy Wasm y ambos
builds release. Wrangler 4.174.0 completa el custom build; en esta sesión no puede
escuchar en loopback (`listen EPERM`). Supabase está instalado, pero su consulta
de versión falla por escritura de telemetría en `~/.supabase` fuera del sandbox.

La configuración corregida llama a `cargo xtask build-worker`, que ejecuta
`worker-build --release . --locked` desde el paquete Worker. Así se evita leer
Cargo.toml raíz como un paquete. No agregar un `[package]` artificial al workspace.
Tras exportar las variables del apartado de instalación, puede ejecutarse:

```bash
cargo xtask check-spikes
cargo xtask build-spikes
tooling/wrangler/node_modules/.bin/wrangler dev --local --config spikes/001-compatibility/worker/wrangler.toml
```

La validación HTTP debe completarse desde Terminal de macOS. El resto del inventario
inicial conserva los resultados históricos de antes de instalar las herramientas;
el [informe](../specs/001-foundation/validation-report.md) registra el estado nuevo.

El repositorio GitHub enlazado ya contiene los documentos. Fue consultado por el
conector en lectura, sin configurar remoto local ni publicar cambios. Commit de
referencia: `097b16b6c7f5e267abb665872357e39d2f0a1a16`. Constitución canónica
0.2.0 recuperada exactamente; blob `4e49e41130534de557e6ef66521e7407163ef60b`.

## Inventario inicial anterior a la instalación

| Herramienta | Resultado real |
|---|---|
| Git | 2.49.0; `git init --initial-branch=001-foundation` falla: `.git: Operation not permitted` |
| Spec Kit | 1.2.2.dev0; assets incluidos, no necesita red para init |
| uv | 0.13.1 |
| Rustup, rustc, Cargo | No encontrados en PATH; tampoco `.cargo`/`.rustup` en home inspeccionado |
| wasm32-unknown-unknown | No verificable sin rustup; no instalado por esta sesión |
| Trunk, worker-build, Wrangler | No encontrados |
| Supabase CLI, psql | No encontrados |
| Node / npm | 22.22.3 / 10.9.8; solo tooling oficial Wrangler |
| Docker | CLI 28.0.4; app instalada; `docker info` no conecta con el daemon. No se iniciaron contenedores |
| Xcode | clang localizado con `xcrun --find clang` |
| Chrome | 159.0.8154.107 |
| Safari WebDriver | Incluido con Safari 27.2; permiso de automatización y E2E no probados |
| wasm-bindgen-test-runner, geckodriver, chromedriver | No encontrados en PATH |

`curl --head` contra static.rust-lang.org, crates.io, registry.npmjs.org y github.com
terminó con código 6, `Could not resolve host`. El conector GitHub y la herramienta
web sí permiten leer documentación; ese acceso no instala binarios en la terminal.

## Spec Kit disponible

Se revisaron `specify version`, `specify init --help`, `specify check`, templates y
skills de la versión instalada. Primero se inicializó una copia temporal, sin tocar
los documentos originales. La instalación Codex local falló al crear `.agents`
(`Operation not permitted`). La integración oficial genérica tuvo éxito:

```bash
specify init --here --integration generic --integration-options='--commands-dir .specify/commands/' --script sh --non-interactive --force
```

`--force` se usó tras revisar el scaffold temporal y confirmar que no existían
`.agents`/`.specify` originales en esta raíz. No se sobrescribieron README, ADR,
AGENTS ni specs. Los scripts shell incluidos son **herramientas oficiales externas
de Spec Kit**, sin modificaciones; no automatización de negocio propia.
Comandos resueltos en `.specify/commands`, integración OK; sin hooks de extensión.

La constitución generada para suplir la ausencia fue reemplazada por la original
0.2.0 cuando GitHub la publicó; no se mantiene una constitución paralela ni se
modifica su versión. No se ejecuta `speckit-specify` para duplicar la spec existente.

## Instalación preparada para una terminal del Mac con red y permisos

Los comandos siguientes documentan la instalación inicial y no crean servicios
cloud. Las herramientas ya están presentes: no reinstalarlas para resolver el
error del workspace. Los pins están en [versions.toml](../tooling/versions.toml).
Cargo.lock y package-lock.json ya existen; los checks/builds usan el lock de Cargo.

En una terminal del Mac, comprobar la raíz antes de continuar:

```bash
cd /Users/alexis/Documents/proyectos/personal/LiveVentas
pwd
ls -la
git init --initial-branch=001-foundation
git status --short
```

Si ya existe `.git`, inspeccionar el estado antes de inicializar; no cambiar rama,
remoto ni empatar historiales automáticamente. El enlace GitHub es referencia,
no autorización para añadir origin, hacer commit, push o publicar.

Instalación Rust local al proyecto en Mac arm64:

```bash
mkdir -p .tools/downloads .tools/bin
export CARGO_HOME="$PWD/.tools/cargo"
export RUSTUP_HOME="$PWD/.tools/rustup"
export PATH="$PWD/.tools/bin:$CARGO_HOME/bin:$PATH"
curl --fail --location --proto '=https' --tlsv1.2 https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init -o .tools/downloads/rustup-init
curl --fail --location --proto '=https' --tlsv1.2 https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init.sha256 -o .tools/downloads/rustup-init.sha256
shasum -a 256 .tools/downloads/rustup-init
cat .tools/downloads/rustup-init.sha256
```

Comparar ambos hashes antes de ejecutar. El bootstrap oficial sigue su URL estable;
registrar versión/hash descargado al instalar. La toolchain queda fijada:

```bash
chmod u+x .tools/downloads/rustup-init
.tools/downloads/rustup-init -y --no-modify-path --profile minimal --default-toolchain 1.100.1
rustup component add rustfmt clippy --toolchain 1.100.1
rustup target add wasm32-unknown-unknown --toolchain 1.100.1
rustc --version
cargo --version
rustup target list --installed
cargo install --locked --version 0.22.2 trunk --root "$PWD/.tools"
cargo install --locked --version 0.9.0 worker-build --root "$PWD/.tools"
```

Cargo forma parte de la toolchain Rust; no se instala desde npm. Las variables
deben conservarse en cada terminal que ejecute el proyecto; no se cambia el perfil
global del usuario. Instalar las dependencias transitivas de las herramientas
requiere red y puede tardar; registrar las versiones realmente obtenidas.

Wrangler se mantiene aislado de la aplicación frontend:

```bash
npm install --prefix tooling/wrangler --package-lock-only
npm ci --prefix tooling/wrangler
tooling/wrangler/node_modules/.bin/wrangler --version
```

Revisar y versionar el lock generado antes de repetir `npm ci`. El manifest solo
incluye Wrangler 4.174.0, sin scripts propios ni dependencias UI. Su requisito
Node >=22.19.0 es compatible documentalmente con el Node 22.22.3 observado.

Supabase CLI oficial para este Mac arm64, con checksum publicado:

```bash
curl --fail --location --proto '=https' --tlsv1.2 https://github.com/supabase/cli/releases/download/v3.6.0/supabase_3.6.0_darwin_arm64.tar.gz -o .tools/downloads/supabase_3.6.0_darwin_arm64.tar.gz
shasum -a 256 -c tooling/checksums/supabase-3.6.0-darwin-arm64.sha256
tar -tzf .tools/downloads/supabase_3.6.0_darwin_arm64.tar.gz
tar -xzf .tools/downloads/supabase_3.6.0_darwin_arm64.tar.gz -C .tools/bin supabase
supabase --version
supabase --help
```

Revisar la lista del archivo antes de extraer. CLI v3 tiene cambios: comprobar
comandos locales y configuración vigentes antes de iniciar Supabase. No ejecutar
reset, link de proyecto, db push, login cloud ni aprovisionamiento. Docker/DB y
fixtures corresponden al spike local T003, con directorio/BD dedicados.

## Validación que sigue

En una instalación inicial, generar los locks una sola vez. En el estado actual,
continuar con los locks existentes:

```bash
cargo xtask doctor
cargo xtask check-spikes
cargo xtask build-spikes
```

Registrar cada resultado real, revisar Cargo.lock y exigir `--locked` en sucesivas
validaciones. `cargo xtask` contiene únicamente automatización Rust. Los PoC están
en [spikes/001-compatibility](../spikes/001-compatibility/README.md).
Ni compilar el driver ni abrir la pantalla de prueba valida Auth, RLS o Hyperdrive.

Fuentes: [Rust](https://doc.rust-lang.org/stable/releases.html),
[Wrangler 4.174.0](https://github.com/cloudflare/workers-sdk/releases/tag/wrangler@4.174.0),
[requisito Node](https://raw.githubusercontent.com/cloudflare/workers-sdk/wrangler@4.174.0/packages/wrangler/package.json),
[Supabase assets](https://github.com/supabase/cli/releases/expanded_assets/v3.6.0),
[Trunk](https://github.com/trunk-rs/trunk/releases/tag/v0.22.2).
