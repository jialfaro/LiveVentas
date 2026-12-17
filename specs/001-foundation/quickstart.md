# Validación prevista — 001

**Estado: T001–T004 validadas localmente; gate local listo para revisión.**
Check/clippy por target, formato, builds y pruebas HTTP del scaffold pasan.
PostgreSQL real, TLS, transacciones, RLS y restricciones de Data API pasan en el
entorno local. Auth real, onboarding, cuotas y E2E pasan; el pool remoto sigue
pendiente antes del piloto. No se inició 002 ni se desplegó la aplicación.
Prerrequisitos/instalación: [development-environment.md](../../docs/development-environment.md).
Resultados que sí se observaron: [sesión T004](session-t004.md).

## Auth y tiendas por HTTPS

Con Supabase local saludable, activar CARGO_HOME/RUSTUP_HOME/PATH como indica README.
Si se actualizó la plantilla de correo en un stack anterior, detener **solo**
`liveventas-foundation-local` con `supabase stop --project-id liveventas-foundation-local`
y arrancar con `cargo xtask start-local-stack`;
conservar backup/volúmenes. No copiar la salida de claves.

```bash
cargo xtask prepare-postgres
cargo xtask migrate-foundation
cargo xtask prepare-auth
cargo xtask build-auth
export WRANGLER_SEND_METRICS=false
export WRANGLER_WRITE_LOGS=false
tooling/wrangler/node_modules/.bin/wrangler dev --local \
  --config .tools/foundation-auth/wrangler.toml \
  --https-cert-path .tools/postgres-tls/server.crt \
  --https-key-path .tools/postgres-tls/server.key
```

Registrar usuario sintético en https://127.0.0.1:8788/registro y confirmar con el
código de Mailpit http://127.0.0.1:54324. Login, crear tienda, selector y logout.
Identificador propio en «Mi identificador de usuario»; el OWNER lo usa para añadir
SELLER si hay cupo. FREE incluye solo al OWNER; no existe compra/cambio de plan.
Las credenciales locales se generan bajo .tools/foundation-auth (directorio 700,
archivo .dev.vars 600). No se añaden al repo ni al bundle. HTTP ordinario del
scaffold no habilita Auth: requiere HTTPS. Ninguna confianza global se modifica.

Con 8788 y 9515 libres y ChromeDriver compatible:

```bash
cargo xtask test-auth
cargo test --locked -p liveventas-persistence --features native,test-support --test rls --test onboarding
cargo xtask verify-clean-foundation
```

Test-auth compila UI/Worker local y ejecuta Auth, tenancy, E2E y abuso. Usa Chrome
headless con perfil efímero y emulación de 390 px. CHROMEDRIVER/CHROME_BINARY son
overrides opcionales del harness; no habilitar acceso WebDriver al navegador personal.
Verify-clean inicia otro stack nuevo en los puertos loopback anunciados por el comando, aplica todas las migraciones
registradas (las dos de 001 y catálogo al trabajar en la rama 002),
prueba DB/HTTPS/Auth/API/UI y lo detiene conservando volúmenes. Nunca resetea el
stack habitual. Requiere esas herramientas/TLS ya preparados, no reinstala el Mac.

## Scaffold 001 verificado

Con el entorno local del apartado siguiente activado:

```bash
cargo xtask check-repository
cargo fmt --all -- --check
cargo clippy --locked -p xtask -p liveventas-api -p liveventas-contracts -- -D warnings
cargo test --locked -p xtask -p liveventas-api -p liveventas-contracts
cargo test --locked -p liveventas-foundation-tests --test openapi
cargo xtask build-foundation
cargo xtask test-http
cargo audit
```

Test-http exige 8788 libre, arranca Wrangler solo en loopback, comprueba catorce
casos HTTP y assets Wasm/JS/CSS, y cierra su servidor. No usa el PoC 8787 ni DB.
Para ver el scaffold: ejecutar Wrangler con apps/api/wrangler.toml y abrir 8788;
detenerlo antes de test-http. UI en / y /fundamentos. API health status=ok.

Prueba de componente ejecutada en este Mac con Chrome/driver 159.0.8154.107:

```bash
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner
export CHROMEDRIVER="$PWD/.tools/webdriver/chromedriver-mac-arm64/chromedriver"
export WASM_BINDGEN_TEST_ONLY_WEB=1
cargo test --locked -p liveventas-web --features browser --target wasm32-unknown-unknown --test components
```

Runner 0.2.130 instalado en .tools; comandos de instalación fijados en
.github/workflows/ci.yml (Linux con Chrome for Testing fijado), versión inventariada
en tooling/versions.toml. No se cambió el perfil de Chrome ni ajustes de Safari.
Resultados, advertencias y límites: [evidencia T001/T002](session-t001-t002.md).

## Persistencia T003 verificada localmente

Con Supabase ejecutándose en la red loopback:

```bash
cargo xtask prepare-postgres
cargo xtask test-postgres-probe
cargo xtask migrate-foundation
cargo test --locked -p liveventas-persistence --no-default-features --features native --test rls
cargo xtask test-rls-worker
cargo xtask test-data-api
cargo xtask test-db-constraints
```

Prepare activa TLS y crea solo claves de desarrollo locales; migrate verifica el
SHA256 antes de aplicar una migración nueva o conservar la ya aplicada. No usar
reset, no-backup ni db push. La migración ya aplicada no se edita ni se borra.
Tests fallan si falta DB/TLS/roles/fixtures; no omiten silenciosamente la suite.
Detalles de CA, identidad sintética y separación del pool remoto:
[guía del spike](../../spikes/001-postgres/README.md) y [evidencia T003](session-t003.md).

## Comprobaciones disponibles ahora

Desde la raíz, activar las herramientas existentes sin cambiar el perfil global:

```bash
export CARGO_HOME="$PWD/.tools/cargo"
export RUSTUP_HOME="$PWD/.tools/rustup"
export PATH="$PWD/.tools/bin:$CARGO_HOME/bin:$PATH"
export WRANGLER_LOG_PATH="$PWD/.tools/logs/001-local.log"
export WRANGLER_SEND_METRICS=false
```

Estos comandos de Spec Kit usan la integración local y conservan los artefactos:

```bash
pwd
ls -la
git hash-object .specify/memory/constitution.md
specify integration status
SPECIFY_FEATURE_DIRECTORY=specs/001-foundation SPECIFY_FEATURE=001-foundation bash .specify/scripts/bash/setup-plan.sh --json
bash .specify/scripts/bash/setup-tasks.sh --json
bash .specify/scripts/bash/check-prerequisites.sh --json --require-spec --require-tasks --include-tasks
```

Esperado: constitución blob `4e49e41130534de557e6ef66521e7407163ef60b`, integración
genérica OK y paths de la **misma** spec 001. El valor BRANCH del setup es un
identificador de feature; no demuestra que Git haya creado la rama.

## PoC después de instalar las herramientas

```bash
cargo xtask doctor
cargo xtask check-spikes
cargo xtask build-spikes
cargo tree --locked -p liveventas-spike-web -e features --target wasm32-unknown-unknown
cargo tree --locked -p liveventas-spike-worker -e features --target wasm32-unknown-unknown
tooling/wrangler/node_modules/.bin/wrangler dev --local --config spikes/001-compatibility/worker/wrangler.toml
```

Ambos builds ya verificados: Trunk genera dist y worker-build genera su enlace
JS/Wasm. Cargo.lock existe y no necesita regenerarse. Wrangler invoca
`cargo xtask build-worker`, que fija el directorio del paquete Worker, evitando
leer la raíz virtual del workspace como `[package]`.

Desde Terminal de macOS, abrir localhost según salida real de Wrangler: `/` y recarga `/prueba`
muestran pantalla técnica; `/v1/health` JSON de PoC y `/v1/desconocido` 404 JSON.
No usar `--remote`, deploy ni binding remoto. Medir artefactos sin publicarlos.

El PoC PostgreSQL **no se invoca** por HTTP: compilar `connect_raw`/transacción no
demuestra conexión ni rollback reales. Estas pruebas corresponden a T003.

## Matriz después de aprobar e implementar 001

La configuración de infraestructura local ya está preparada y validada:

```bash
.tools/bin/supabase config validate
.tools/bin/supabase start --network-id liveventas-foundation-loopback
cargo xtask check-local-stack
```

Config validate y check-local-stack ya pasan; stack reiniciado en red loopback,
con el mismo volumen PostgreSQL. Start puede descargar imágenes Docker; no es
implementación de T003 ni demuestra RLS/Auth/TLS. La red ya está creada en este
Mac; instrucciones de creación y reinicio para otras instalaciones en la guía.
No pegar secretos de la salida. Guía:
[supabase/README.md](../../supabase/README.md). No usar login/link/reset/db push
ni `--ignore-health-check`. Las migraciones de negocio siguen sin existir.

Domain/application de esta sección siguen pendientes. Persistence ya tiene
conectores native/worker separados y sus tests; la API de negocio no está conectada.
API/web/contracts
y pruebas HTTP/componentes/OpenAPI ya existen y tienen comandos verificados arriba.
Las features indicadas se crearán con separación de target; no se usa all-features.

| Target | Comandos previstos | Criterio |
|---|---|---|
| Core host | `cargo check/clippy/test --locked -p liveventas-domain -p liveventas-application -p liveventas-contracts` (cada subcomando separado) | Reglas y DTO sin dependencias de plataforma |
| Persistencia native | `cargo test --locked -p liveventas-persistence --no-default-features --features native` | DB real, contexto reutilizado, RLS y rollback; falla si DB no disponible |
| Persistencia Worker | `cargo check --locked -p liveventas-persistence --target wasm32-unknown-unknown --no-default-features --features worker` | Sin runtime Tokio nativo; transporte Socket compatible |
| API Worker | `cargo check/clippy --locked -p liveventas-api --target wasm32-unknown-unknown --features worker` (por separado); worker-build desde apps/api | Wasm y worker local ejecutables |
| Web browser | `cargo check/clippy --locked -p liveventas-web --target wasm32-unknown-unknown --features browser` (por separado); Trunk desde apps/web | CSR/Router y build release |
| Componentes Wasm | cargo test del paquete browser con wasm-bindgen-test-runner y browser/driver verificados | Ejecuta componentes en navegador; no solo compilación |
| HTTP/Auth/E2E | `cargo test --locked -p liveventas-foundation-tests` con servicios locales y driver listos | Login/alta/selector/logout, errores, CSRF y acceso A/B |

Antes de ejecutar, el harness verificará servicios loopback, fixtures sintéticas,
rol DB runtime/migrador separados y configuración fuera de Git. No exponer ni
imprimir credenciales. No resetear BD existente; usar una instancia dedicada nueva.

## Escenarios mínimos observables

1. OWNER sintético inicia sesión, crea una tienda y obtiene OWNER + FREE. Repetir
   clave/cuerpo conserva un único resultado; distinto cuerpo devuelve 409.
2. Fallo inyectado entre inserts revierte tenant/membership/plan/audit/idempotencia.
3. Usuario A no lee ni modifica B por API/SQL. Sin contexto tampoco hay datos;
   tras commit/rollback/error, reutilizar conexión no conserva identidad previa.
4. SELLER no administra roles/planes. Propuesta P2: FREE no admite segundo miembro;
   la fixture con capacidad respeta cuota incluso con solicitudes concurrentes.
5. Cookies HttpOnly/Secure probadas también sobre HTTPS local, CSRF denegado,
   refresh/expiración/logout reales, ningún JWT visible a UI ni en logs.
6. Rutas SPA recargan; API nunca cae a HTML; contrato OpenAPI valida respuestas.
7. Auditoría de dependencias/secretos y checks de arquitectura pasan; CI no despliega.

El gate 001 necesita evidencia de estos escenarios y decisión P2. La prueba del
pool Hyperdrive remoto permanece separada y necesita autorización específica.
