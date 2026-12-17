# Validaciones reales y cierre de preparación — 001

## Continuación local — decisión 2026-12-17

El propietario indicó continuar mientras resuelve la facturación de Actions.
El gate funcional original (A/B, login y creación de tienda) está probado
localmente y permite desarrollar 002. CI Linux sigue pendiente, sin aprobar ni
reintentar: [decisión y límites](gate-review.md). Sin despliegue ni cambios cloud.
Los estados «gate abierto / 002 sin iniciar» de las entradas inferiores describen
el momento de esas entradas, anterior a esta decisión.

## CI Linux — actualización 2026-12-17

[Evidencia y corrección](ci-linux.md): intento 3 ejecuta jobs; native pasa,
postgres-local falla en start. Se reprodujo la autoaplicación de migraciones con
un checkout completo y se corrigió sin modificar SQL aplicado. Test limpio real,
Auth/API/E2E y diagnósticos sin secretos pasan localmente. Pendiente nuevo run
Linux; gate abierto, 002 sin iniciar. La corrección 64eb8ce se subió y GitHub
bloqueó el nuevo run 49981716978 antes de ejecutar pasos. Native y wasm del intento
anterior sí pasaron. Reanudar el run nuevo, no el commit anterior. Lo siguiente
conserva el registro histórico de la entrega.

## Revisión vigente del gate

Ver [gate-review.md](gate-review.md). Revisión local y navegación con latencia
aprobadas; historias Git unidas sin cambiar contenido. Main integrado y CI manual
iniciado con autorización explícita. Run 49977716577 bloqueado por facturación
de la cuenta GitHub antes de ejecutar pasos: no hay validación Linux. Gate abierto,
002 sin iniciar, sin deploy ni cambios de facturación. Lo siguiente es histórico.

## Estado vigente: T001–T004 verificadas localmente

[Informe T004](session-t004.md): Auth real HTTPS, cookies/CSRF, expiración y refresh
concurrente; onboarding atómico/idempotente, cuota SELLER, aislamiento API/DB y
E2E escritorio/móvil pasan. Arranque desde otro stack vacío comprobado sin reset
del habitual. Gate local listo para revisión; no se inició 002 ni se desplegó.
Pool remoto y run CI Linux pendientes. Apartados siguientes: registro histórico.

## Estado vigente: T003 local verificada

[Informe T003](session-t003.md): TLS, transacciones/rollback, rol restringido,
RLS nativa/Worker y Data API A/B pasan. Migración 202612160001 aplicada y hash
conservado. T004, gate 001 y validación Hyperdrive remoto pendientes. La evidencia
del proxy local no se confunde con TLS del tramo interno ni pool del proveedor.

## Estado vigente: implementación T001/T002

Ver [evidencia de esta sesión](session-t001-t002.md): scaffold API/web/DTO,
tests nativos, HTTP real, componente Wasm en Chrome y OpenAPI incremental pasan.
T001/T002 marcadas completas por evidencia local; CI manual preparada, sin run
remoto. T003/T004 y gate 001 pendientes. RustSec mantiene dos advertencias
transitivas unmaintained, sin ignorarlas. Los apartados siguientes son históricos.

## Actualización: bindings loopback corregidos y verificados

Al continuar 001 se inspeccionaron los bindings reales: HostIp vacío en API,
DB y correo explicaba la publicación inicial en 0.0.0.0. Se contrastaron fuentes
oficiales de [Docker bridge](https://docs.docker.com/engine/network/drivers/bridge/)
y [Supabase network-id](https://supabase.com/docs/reference/cli/supabase-start)
y la ayuda `supabase stop --help` de la versión instalada.

Se creó exclusivamente la red local `liveventas-foundation-loopback`, driver
bridge, opción com.docker.network.bridge.host_binding_ipv4=127.0.0.1. Se detuvo
solo liveventas-foundation-local con backup=true y se arrancó con network-id.
Sin no-backup, all, reset ni eliminación manual de volúmenes/redes. El volumen
`supabase_db_liveventas-foundation-local` sigue montado en la misma ruta
`/var/lib/postgresql/data`; no se afirma comparación de contenido fila por fila.
No se modificó la configuración global de Docker ni recursos cloud.

| Comando ejecutado | Resultado real |
|---|---|
| Docker inspect de bindings/red/mounts antes y después | Código 0; HostIp inicialmente vacío, puertos efectivos después solo 127.0.0.1:54321/54322/54324; mismo volumen DB |
| `docker network create --driver bridge --opt com.docker.network.bridge.host_binding_ipv4=127.0.0.1 --label liveventas.scope=001-foundation liveventas-foundation-loopback` | Código 0 |
| `.tools/bin/supabase stop --project-id liveventas-foundation-local` | Código 0, backup=true |
| `.tools/bin/supabase start --network-id liveventas-foundation-loopback` | Código 0; salida descartada para no registrar credenciales |
| `docker ps` del proyecto | Cinco contenedores: DB/Auth/gateway/correo healthy, REST en ejecución |
| `docker network inspect` | bridge\|127.0.0.1 |
| `cargo fmt --all` | Código 0 |
| `cargo clippy --locked -p xtask -- -D warnings` | Código 0 |
| `cargo test --locked -p xtask` | Código 0; dos tests pasan: rechazo de binding público/ausente/extra/puerto erróneo y aceptación del loopback esperado |
| `cargo xtask check-local-stack` | Código 0; tres bindings y salud DB/gateway/correo verificados; pg_isready acepta conexiones |

El nuevo diagnóstico es Rust, solo lectura, sin dependencias nuevas, consultas
de claves, logs de JWT, SQL o mutaciones de negocio. Falla si falta Docker/stack
o si los bindings difieren del loopback esperado; no omite pruebas silenciosamente.
Usar siempre start con network-id y comprobar el estado: un start directo tras
eliminar contenedores podría volver a crear una red con bindings predeterminados.

Archivos modificados: `xtask/src/main.rs`, nuevo `xtask/src/local_stack.rs`,
`supabase/README.md`, `docs/development-environment.md`,
`specs/001-foundation/{plan,tasks,quickstart,validation-report}.md`.
No cambiaron Constitución, ADR, spec, configuración Supabase, dependencias ni locks.
T001/T002 parciales: siguen CI/auditorías, scaffold definitivo, componentes Wasm y
HTTP completo. T003/T004 y gate 001 pendientes; no se implementó negocio ni RLS.
No se comprobó conectividad desde LAN; la evidencia es Docker inspect y health
local, sin afirmar aislamiento ante contenedores privilegiados o TLS.

## Actualización: stack Supabase local en ejecución

El usuario aportó salida de `.tools/bin/supabase start`: entorno local ya en
ejecución, con Mailpit y API disponibles. No se almacena en este informe el bloque
de claves ni la cadena de conexión que aparecieron en la salida compartida.

El agente ejecutó, con permisos ampliados y sin cambios de servicios:

- `docker ps --filter label=com.supabase.cli.project=liveventas-foundation-local --format '{{.Names}}\t{{.Status}}\t{{.Ports}}'`: código 0. Cinco contenedores del proyecto correcto: DB, Auth, gateway y correo healthy; REST en ejecución sin indicador health en esa salida.
- `docker exec supabase_db_liveventas-foundation-local pg_isready -h 127.0.0.1 -p 5432`: código 0, accepting connections.

Esto verifica identidad del stack y disponibilidad básica de PostgreSQL. No
prueba login/refresh, TLS, driver Rust/Worker, transacciones, RLS ni pool. El
proyecto coincide con config.jsonc; no se asumió que «already running» garantizara
por sí solo la configuración correcta. No se reiniciaron ni modificaron servicios.

Observación de red real: Docker publica API 54321, DB 54322 y Mailpit 54324 en
0.0.0.0. La URL 127.0.0.1 mostrada por Supabase no demuestra restricción a loopback.
Queda pendiente limitar los bindings para mantener el entorno accesible solo
desde el Mac; no se ha probado accesibilidad desde la LAN ni se afirma publicación
en Internet. No cargar datos reales ni usar credenciales productivas.

Entorno base disponible. Siguiente trabajo de 001: completar CI/auditorías T001,
scaffold definitivo y componentes/HTTP completos T002 y aislamiento de red local;
después ejecutar el spike DB T003. T001/T002 parciales; T003/T004 y gate 001
pendientes. Ninguna tarea completa solo por arrancar servicios.

Archivos editados en esta actualización: este informe, tasks.md,
docs/development-environment.md y supabase/README.md. Solo documentación; sin
nuevas migraciones, datos, código, cloud, commit, push o cambios de ADR.

## Actualización: Supabase CLI confirmado y configuración local preparada

El usuario aportó versión `3.6.0` y ayuda completa desde su Terminal. El agente
consultó `init --help`, `start --help` y `config --help` del binario existente:
comandos locales, configuración JSONC y validador disponibles. Se ejecutó
`supabase init` sin force ni modo experimental; no había carpeta supabase previa.
Solo se generaron archivos de configuración/guía, sin iniciar contenedores.

Se ajustó `supabase/config.jsonc` al entorno 001: proyecto dedicado
`liveventas-foundation-local`, PostgreSQL 17, Auth y bandeja de correo local,
rotación refresh y confirmación de email activas. Data API expone solo public,
con auto_expose_new_tables=false; esquema operativo privado nunca incluido.
Sin seed inexistente, SMTP externo, claves externas, Studio/IA, Storage, Realtime,
Analytics ni Edge Runtime. HTTP local no certifica TLS/cookies Secure. Esta
configuración no implementa rol runtime, RLS, migraciones ni casos de uso.

| Comando ejecutado por el agente | Resultado |
|---|---|
| `supabase init --help`, `start --help`, `config --help` | Código 0; sintaxis de CLI 3.6.0 revisada |
| `.tools/bin/supabase init` | Código 0; genera config.jsonc, README y .gitignore |
| `.tools/bin/supabase config validate` tras ajustar configuración | Código 0; valid=true, complete=true, remotes=[], unknown_values=0, errors=[], warnings=[] |
| `cargo xtask doctor` con entorno local y log Wrangler dentro del proyecto | Código 0; todas las versiones, incluido Supabase 3.6.0 y Wrangler 4.174.0 |
| Check-prerequisites oficial de Spec Kit | Código 0; artefactos de la misma spec 001 presentes |
| `git check-ignore` | .env, .dev.vars y supabase/.temp ignorados |

Las consultas CLI, init, validate y doctor requirieron permisos ampliados por la
escritura de telemetría del CLI fuera del sandbox. Autorización automática concedida;
sin cambios de HOME ni políticas de permisos. No hubo descarga/instalación nueva,
arranque Docker, cloud, deploy, migraciones, reset, commit, push ni cambio de ADR.
El intento inicial de reemplazo de configuración mediante apply_patch fue
rechazado por formato (dos operaciones sobre el mismo path); no cambió archivos.
Luego se escribió la configuración declarativa y se validó con el CLI real.

Archivos de esta actualización: `supabase/{config.jsonc,README.md,.gitignore}`,
`tooling/versions.toml`, `docs/development-environment.md`, y
`specs/001-foundation/{plan,tasks,quickstart,validation-report}.md`.
El cambio TOML→JSONC afecta solo la ruta técnica del plan; no el stack ni hosting.

Siguiente paso de entorno: `.tools/bin/supabase start` en Terminal, que puede
descargar imágenes oficiales. Compartir solo estado de salud/errores redactados,
sin claves ni cadenas de conexión. No usar ignore-health-check ni reset.
Este arranque no sustituye los gates de T001/T002 antes de implementar T003.
T001/T002 parciales; T003/T004 y gate 001 siguen pendientes. Ninguna casilla
marcada completa por validar configuración; DB/Auth/RLS/TLS no ejecutados.

## Actualización: Docker confirmado en Terminal del usuario

El usuario ejecutó `docker info --format '{{.ServerVersion}}'` desde LiveVentas
y compartió la salida `28.0.4`. Esto confirma acceso al daemon Docker desde su
Terminal. No es una ejecución del agente y no demuestra que PostgreSQL/Supabase
estén iniciados. El acceso al socket desde el sandbox sigue sin verificarse de
nuevo; los errores históricos de permisos no describen la Terminal del usuario.

Siguiente comprobación de entorno: versión y ayuda del binario Supabase existente,
sin reinstalar, crear proyecto cloud ni iniciar/resetear bases. T001/T002 siguen
parciales y T003/T004 pendientes de sus gates. Esta actualización solo modifica
este informe, tasks.md y docs/development-environment.md; no ejecuta tests ni
servicios. El smoke HTTP aportado anteriormente permanece aprobado en el Mac.

## Actualización: smoke HTTP aprobado en Terminal del usuario

El usuario compartió la salida completa de `cargo xtask smoke-http` ejecutado
desde la raíz del proyecto, con las herramientas locales activadas. Las seis
comprobaciones finalizaron correctamente:

| Ruta | Navegación | Status | Content-Type |
|---|---|---|---|
| `/v1/health` | no | 200 | application/json; charset=utf-8 |
| `/v1` | sí | 404 | application/json; charset=utf-8 |
| `/v1/desconocido` | no | 404 | application/json; charset=utf-8 |
| `/v1/desconocido` | sí | 404 | application/json; charset=utf-8 |
| `/` | sí | 200 | text/html; charset=utf-8 |
| `/prueba` | sí | 200 | text/html; charset=utf-8 |

Salida final: «6 comprobaciones HTTP del PoC correctas. Auth, DB y RLS no
evaluados.» El harness también comprueba el cuerpo técnico esperado en estos
casos. Evidencia aportada por el usuario; no es una ejecución del agente ni
demuestra renderizado/componentes en navegador, métodos inválidos, Auth o DB.

Queda verificado el smoke de routing del PoC en el Mac. El fallo de conexión del
sandbox registrado más abajo conserva valor histórico, pero ya no es una prueba
pendiente para ese entorno del usuario. T002 sigue parcial: scaffold definitivo,
contratos, pruebas HTTP completas y componentes Wasm pendientes. T001 mantiene
pendientes CI/auditorías. No se inicia T003 sin sus gates. En ese momento la salida
aportada no incluía `docker info`; la actualización superior ya confirma Docker.
Gate 001 pendiente; T003/T004 sin verificar. No se marca completa ninguna tarea.

En esta actualización se editaron únicamente este informe, tasks.md, quickstart.md,
plan.md y docs/development-environment.md para registrar la evidencia. No se
ejecutó nuevamente el smoke ni se modificó código, configuración, ADR o spec.

## Revisión de arranque solicitada — 2026-12-16

Este apartado registra el estado de aquella revisión; los siguientes
conservan el historial previo. Alcance: leer instrucciones, verificar herramientas,
preparar entorno y actualizar el plan Spec Kit. Sin implementación funcional nueva.
Se conserva el registro documental previo de aprobación sin ampliar el pedido actual.
**Gate 001 pendiente; no se abre 002.**

Spec Kit instalado: 1.2.2.dev0, integración genérica en `.specify/commands/`;
no hay skills Codex locales ni `.specify/extensions.yml`. Se leyeron los comandos
plan/tasks de esta instalación y se ejecutaron sus setups sin repetir init.
Plan, research, data-model, contratos, quickstart y tareas existentes apuntan a
`specs/001-foundation/spec.md`. No se generó una spec duplicada.

| Comando/comprobación de esta revisión | Resultado observado |
|---|---|
| `specify version`, `specify integration status`, `specify check` | 1.2.2.dev0; OK; 0 managed files modificados/faltantes, 0 paths inválidos |
| `setup-plan.sh --json` con feature explícita 001 | Código 0; conserva plan existente; rama `001-foundation` |
| `setup-tasks.sh --json` | Código 0; resuelve template y entradas existentes |
| `check-prerequisites.sh --json --require-spec --require-tasks --include-tasks` | Código 0; artefactos de 001 presentes |
| `git --version`, rama y HEAD | Git 2.49.0; rama `001-foundation`; HEAD aún sin commit (`Needed a single revision`) |
| `git status --short`, `git config --get remote.origin.url` | Archivos existentes sin seguimiento; origin no configurado; no se alteró Git |
| `cargo xtask doctor` con entorno `.tools` | Código 1 en Supabase CLI: EPERM al escribir `~/.supabase/telemetry.json.tmp.*`; doctor incompleto |
| Salida parcial de doctor | Rustup 1.29.3; rustc/Cargo 1.100.1; targets aarch64-apple-darwin y wasm32-unknown-unknown; Trunk 0.22.2; worker-build 0.9.0 |
| Wrangler `--version` | 4.174.0; inicialmente imprime EPERM de log global. Repetido con WRANGLER_LOG_PATH en `.tools/logs/001-planning.log` y métricas desactivadas: código 0 sin ese error |
| `node --version`, `npm --version`, `uv --version` | 22.22.3 / 10.9.8 / 0.13.1; sin instalar nada |
| `docker --version`, `docker info --format '{{.ServerVersion}}'` | CLI 28.0.4; acceso al socket denegado. No establece si el daemon está encendido |
| SafariDriver / Chrome | SafariDriver incluido con Safari 27.2; Chrome 159.0.8154.107 por metadatos de la app; sin automatización de navegador |
| `command -v` con PATH local | wasm-bindgen-test-runner, chromedriver, geckodriver y psql no encontrados |
| `cargo xtask check-spikes` | Código 0: fmt workspace, check xtask y check/clippy Wasm browser + Worker con `-D warnings` |
| `cargo clippy --locked -p xtask -- -D warnings` | Código 0 |
| `cargo xtask build-spikes` | Código 0: Trunk release y worker-build release; artefactos generados ignorados por Git |
| `cargo xtask smoke-http` | Código 1: curl (7), no conecta con 127.0.0.1:8787; las seis comprobaciones no se completan |

No se lanzó Wrangler dev en esta revisión, no se inició Docker ni se ejecutaron
migraciones. Auth, DB/TLS, rollback, RLS, contexto reutilizado, componentes Wasm,
E2E, OpenAPI y auditorías/CI siguen sin verificarse. Los builds prueban compilación,
no una aplicación de negocio completa. T001/T002 parciales, T003/T004 pendientes;
las cuatro tareas permanecen sin marcar.

Reconsulta documental: [Hyperdrive local](https://developers.cloudflare.com/hyperdrive/configuration/local-development/)
conecta directamente a PostgreSQL, sin pool/caché del servicio; [routing SPA](https://developers.cloudflare.com/workers/static-assets/routing/single-page-application/)
requiere worker-first para controlar respuestas API al navegar. No se afirma
validación del servicio remoto. La consulta web a docs.rs/worker/0.9.0 falló;
no se utilizó como evidencia nueva.

Archivos editados en esta revisión: `specs/001-foundation/{plan,tasks,research,quickstart,validation-report}.md`,
`docs/development-environment.md` y `tooling/versions.toml`. Se conservan el modelo,
contratos y estructura objetivo ya existentes. Constitución, AGENTS, ADR y spec
base se mantienen sin cambios: `shasum -a 256 -c` confirmó los seis hashes
guardados antes de editar. Check-prerequisites e integration status vuelven a
pasar al cierre. `git diff --check` no reporta errores, pero no inspecciona los
archivos sin seguimiento; no se presenta como una revisión completa del contenido.
Sin código aplicativo nuevo, instalación, datos reales, infraestructura cloud,
costos contratados, URLs publicadas, commits, push ni cambios de remoto.

Siguiente ejecución: completar CI/auditorías T001 y HTTP/componentes T002 con
servicios accesibles; luego T003 en DB local dedicada. Antes de cerrar diseño P2,
resolver el alta SELLER con la capacidad FREE existente; no cambiar cuotas ni
omitir la historia automáticamente. Si falla seguridad/compatibilidad del spike,
detener y pedir decisión antes de cambiar SQL/hosting/ADR.

## Historial previo

Fecha: 2026-12-16. **Gate 001 no aprobado.** Alcance ejecutado: preparación local,
SDD y PoC Rust con builds verificados; ningún caso de uso de negocio, migración,
deploy o escritura remota. Arranque/health HTTP confirmados por el usuario desde
Terminal de macOS; comprobación automatizada completa y DB/Auth aún pendientes.

## Actualización: evidencia del usuario y smoke HTTP Rust

El usuario compartió el registro de Wrangler 4.174.0: custom build correcto,
Assets local, `Ready on http://127.0.0.1:8787`, GET `/` 200, Wasm/JS 200 y
GET `/v1/health` 200. Esto confirma el arranque local y los status reportados;
el registro no contiene el cuerpo de health ni prueba rutas negativas, Auth o DB.
No se atribuye esta evidencia a una ejecución de HTTP realizada por el agente.

Se añadió `cargo xtask smoke-http`, con aserciones Rust y curl como transporte
externo, sin dependencias nuevas. Comprueba seis casos del PoC: health, prefijo
API, API desconocida con/sin navegación, raíz y recarga SPA `/prueba`.
Tras aplicar rustfmt, formato y Clippy de xtask pasan. En esta sesión el comando
sale con código 1 al no poder conectar con 127.0.0.1:8787; no se declara aprobado.
Docker también deniega el acceso al socket local con `operation not permitted`.
No se cambiaron políticas de permisos de la aplicación ni configuración del usuario.

El usuario puede ejecutar el smoke en otra pestaña manteniendo Wrangler abierto.
T001/T002 continúan parciales; no se inició el spike DB sin sus prerrequisitos.

## Actualización: corrección del build de Wrangler

Error reproducido desde raíz: `worker-build --release` lee el Cargo.toml virtual
del workspace y falla con `missing field package`. El manifiesto es válido para
Cargo; worker-build requiere seleccionar un paquete concreto. No se modificó el
Cargo.toml raíz ni se añadió un paquete artificial.

Cambio: `xtask/src/main.rs` añade `build-worker` y comparte la misma función con
`build-spikes`. Fija el directorio del paquete Worker y ejecuta
`worker-build --release . --locked`. El custom build de wrangler.toml ahora llama
a `cargo xtask build-worker`. No requiere shell propio ni otro lenguaje aplicativo.

| Comando ejecutado | Resultado real |
|---|---|
| `worker-build --release` desde raíz, antes del arreglo | Código 1; error original reproducido |
| `cargo fmt --all -- --check` | Código 0 |
| `cargo xtask check-spikes` | Código 0; check de xtask y check/clippy web+worker Wasm con `-D warnings` |
| `cargo clippy --locked -p xtask -- -D warnings` | Código 0 |
| `cargo xtask build-worker` desde raíz | Código 0; release Wasm y enlace Worker generados |
| `cargo xtask build-worker` desde paquete Worker | Código 0; mismo resultado, directorio fijado por el harness |
| `cargo xtask build-spikes` | Código 0; Trunk release y worker-build release |
| Wrangler local desde raíz con configuración corregida | Custom build completo, bindings únicamente Assets local; runtime termina con código 1 por `listen EPERM: operation not permitted 127.0.0.1` |
| `cargo xtask doctor` | Rustup/Rust/Cargo/target/Trunk/worker-build identificados; código 1 en Supabase por permiso de escritura de telemetría en `~/.supabase`, sin llegar al paso Wrangler |

Wrangler se lanzó con `--local --ip 127.0.0.1 --port 18787 --inspector-port 19329`
y persistencia en `.tools/wrangler-state`; telemetría desactivada para ese comando,
log en `.tools/logs/wrangler-build-fix.log`. El proceso terminó al denegarse el
puerto; no quedó servidor en ejecución ni se realizaron pruebas HTTP.

Versiones observadas: Rustup 1.29.3; rustc/Cargo 1.100.1; Trunk 0.22.2;
worker-build 0.9.0; Wrangler 4.174.0. Targets host aarch64-apple-darwin y
wasm32-unknown-unknown instalados. Git ahora está inicializado en 001-foundation,
sin nombres de remoto configurados; Cargo.lock y lock npm del tooling presentes.

Artefactos observados, bytes sin comprimir: Worker Wasm 177877, loader Worker
21306, frontend Wasm 237902. La compilación del adaptador tokio-postgres confirma
solo compatibilidad de tipos/target; no conexión real, TLS, rollback, RLS ni pool.

Archivos propios corregidos: harness Rust y configuración TOML Worker. Se
actualizaron README del PoC, guía, quickstart, research, plan/tareas y este informe.
La constitución original conserva blob `4e49e41130534de557e6ef66521e7407163ef60b`.
T001/T002 siguen parciales; T003/T004 sin iniciar. No se cambió stack/ADR ni se
contrató, desplegó, hizo commit o escribió remotamente.

Los apartados siguientes conservan el **registro histórico anterior a esta
corrección**. Sus bloqueos de instalación/Git y ausencia de compilación ya no
describen el estado actual; prevalece la actualización de esta sección.

## Actualización: aprobación del plan

El propietario aprobó el plan 001 el 2026-12-16. Se registró en plan.md y tasks.md;
no se marcaron tareas completadas ni se modificaron constitución, ADR o spec.
La ejecución continúa sujeta a T001 → T002 → T003 → T004 y sus gates.
Las referencias posteriores a aprobación pendiente describen el cierre de
preparación anterior; esta autorización del plan las sustituye, sin aprobar cloud,
deploy, commits, push, cambios de remoto o fase 002.

Recomprobación tras la aprobación: raíz y archivos ocultos inspeccionados; Cargo,
Rustup, Trunk, worker-build, Wrangler y Supabase siguen sin encontrarse en PATH;
`git status --short` devuelve código 128, sin repositorio Git inicializado;
`curl --head --connect-timeout 5 --max-time 8` al manifest estable Rust vuelve a
fallar con código 6, `Could not resolve host: static.rust-lang.org`.
No fue posible instalar ni compilar; no se ejecutaron tests Rust ni se omitieron
gates para avanzar a negocio. Siguiente paso: resolver red/permisos del entorno
y seguir la guía de instalación local ya preparada.

## Identidad del proyecto y fuente canónica

- `pwd` confirma `/Users/alexis/Documents/proyectos/personal/LiveVentas`.
- `ls -la` y búsqueda con `rg --files --hidden` incluyeron directorios ocultos.
  Inicialmente no existían `.git`, `.specify` ni `.agents` en esta copia.
- El primer acceso al repositorio enlazado devolvió vacío; la consulta posterior
  sí devolvió sus archivos. Se trabajó sobre la lectura más reciente.
- GitHub referencia: `jialfaro/LiveVentas`, rama por defecto `main`, visibilidad
  pública, commit `097b16b6c7f5e267abb665872357e39d2f0a1a16`, árbol
  `6d0e24736797e0b8b5c67c44d83d30c555f85bda`, listado completo no truncado.
- Se recuperó la constitución original **0.2.0**, sin editarla. `git hash-object`
  da `4e49e41130534de557e6ef66521e7407163ef60b`, igual al blob remoto.
- Se compararon mediante hash de blob **20 documentos canónicos** del árbol
  remoto con su copia local: todos coinciden, incluidos AGENTS, README, ADR, PRD,
  dominio/C4, backlog, contratos, prompts y las cinco specs. `.gitignore` se
  recuperó y amplió para herramientas/evidencia locales; se excluyó de esa igualdad.
- No se configuró remoto local, no se clonó/mezcló historial ni se publicó nada.

Fuente de la constitución:
[archivo original fijado al commit](https://github.com/jialfaro/LiveVentas/blob/097b16b6c7f5e267abb665872357e39d2f0a1a16/.specify/memory/constitution.md).

## Comandos ejecutados y resultados

| Comando/acción real | Resultado |
|---|---|
| `specify version` | 1.2.2.dev0, Darwin arm64; funciona |
| `specify --help`, `specify init --help`, `specify check` | Se revisó sintaxis real; init incluye assets sin red |
| `git --version` | 2.49.0 |
| `uv --version` | 0.13.1 |
| `node --version`, `npm --version` | 22.22.3 / 10.9.8 |
| `docker --version` | 28.0.4 |
| `xcrun --find clang` | Clang disponible en Xcode |
| Chrome `--version` | 159.0.8154.107 |
| SafariDriver `--version` | Safari 27.2; no se probó automatización |
| `git init --initial-branch=001-foundation` | Código 1: `.git: Operation not permitted`; **no inicializado** |
| `git rev-parse --show-toplevel`, `git status --short` | Código 128: no es repositorio Git |
| `curl --head` a static.rust-lang.org, crates.io, registry.npmjs.org, github.com | Código 6: `Could not resolve host`; descargas no disponibles |
| `cargo --version`, `rustup --version`, `trunk --version`, `worker-build --version` | Código 127: `command not found` |
| `command -v` para rustc, Wrangler, Supabase CLI, psql y wasm-bindgen-test-runner | No encontrados en PATH |
| `docker info --format '{{.ServerVersion}}'` | No conecta con Docker daemon local; no se arrancaron servicios |
| Init Spec Kit Codex en directorio temporal | Código 0; scaffold revisado antes de tocar raíz |
| Init Spec Kit Codex en proyecto | Código 1 al crear `.agents`: `Operation not permitted` |
| Init oficial genérico con commands-dir `.specify/commands/` | Código 0; scaffold creado sin modificar documentos base |
| `resolve-template.sh constitution-template --json` | Código 0; template resuelto antes de preparar constitución; posteriormente prevaleció la original recuperada |
| `setup-plan.sh --json` con feature explícita 001 | Código 0; conserva plan existente y resuelve la spec canónica |
| `setup-tasks.sh --json` | Código 0; tasks-template y documentos de entrada resueltos |
| `specify artifact info` para templates plan/tasks | Código 0; templates de la instalación inspeccionados |
| `specify integration status` | OK, genérica; 0 managed files modificados/faltantes y 0 manifest paths inválidos |
| `check-prerequisites.sh --json --require-spec --require-tasks --include-tasks` | Código 0; encuentra research, modelo, contratos, quickstart y tasks de 001 |
| `shasum -a 256 -c` sobre documentos base previos al init | Todos los archivos del inventario original coinciden |
| `git hash-object` contra árbol remoto | 20/20 documentos canónicos iguales; constitución original confirmada |
| Búsqueda de tareas con rg | T001–T004, cuatro pendientes, ninguna marcada completa |
| Búsqueda de código propio JS/TS/TSX/Python/PHP | Sin archivos de esos lenguajes; scripts shell son tooling oficial Spec Kit sin modificar |
| `plutil -lint` sobre package.json | El validador plist rechazó JSON; no se tomó como validación del manifest |
| Parse JSON del manifest en el orquestador de herramientas | JSON válido, pin Wrangler 4.174.0, sin scripts propios |

La inspección de GitHub se ejecutó mediante su conector en **lectura solamente**;
su conectividad no resuelve las descargas de la terminal. No hubo solicitud de
permisos adicionales ni intento de eludir el bloqueo de `.git`/`.agents`.

## Qué está validado y qué no

| Área | Evidencia actual | Estado |
|---|---|---|
| Spec Kit y mapeo spec/plan/tasks | Setup y checks oficiales ejecutados | Verificado documentalmente |
| Constitución y documentos fuente | Hash de blobs iguales a commit remoto | Verificado |
| Stack Rust/Wasm/driver | Fuentes oficiales y revisión de manifiestos/API | Compatible documentalmente; **no compilado** |
| Workspace/PoC/harness | Código/manifiestos preparados | Sin fmt/check/clippy/test/build ejecutados |
| Rust/Trunk/worker-build/Wrangler/Supabase | Pins y guía de instalación preparados | No instalados por esta sesión |
| Git local | Init falló | Bloqueado por permisos del entorno |
| Trunk release y worker-build | No invocados sin herramientas disponibles | Pendientes |
| Wrangler/HTTP/SPA | No ejecutados | Pendientes |
| Auth/cookies/CSRF/login/logout | No implementados | Pendientes de aprobación y T004 |
| PostgreSQL/rollback/RLS/pool local | Sin daemon DB ni herramientas | Pendientes de T003 |
| Hyperdrive remoto | No autorizado ni probado | Pendiente antes del piloto; local no lo certifica |
| CI, auditoría deps/secretos y E2E | Definidos en tareas | No ejecutados |

No se generó Cargo.lock ni package-lock.json: faltan resolución/descargas reales.
No se publicó ninguna URL ni se aprovisionaron servicios; presupuesto cloud usado
por estas acciones: sin contratación/aprovisionamiento.

## Archivos creados o modificados

- `.specify/`: integración genérica, comandos, templates, scripts oficiales,
  workflows/puntero de feature y constitución original recuperada. La antigua
  propuesta constitucional local fue retirada para mantener una sola autoridad.
- `specs/001-foundation/`: plan, research, tasks, data-model, quickstart,
  contracts/README y este informe. `spec.md` original permanece idéntica.
- `.gitignore`, Cargo.toml, rust-toolchain.toml y `.cargo/config.toml`.
- `xtask/Cargo.toml` y `xtask/src/main.rs`: harness Rust técnico.
- `spikes/001-compatibility/`: README y paquetes web/worker Rust, HTML y TOML.
- `tooling/`: versiones candidatas, manifest Wrangler aislado y checksum Supabase.
- `docs/development-environment.md`: instalación y resultados reales.

No se crearon apps de negocio, migraciones, tests que aparenten haber pasado,
recursos cloud, commits ni cambios remotos. No se modificaron ADR ni otras specs.

## Revisión de cobertura y decisiones

Las siete aceptaciones explícitas de 001 tienen tarea: builds/routing en T002,
spike en T003, Auth/onboarding/aislamiento/permisos/UI en T004; reproducibilidad y
CI en T001/T004. Los cuatro IDs del backlog se mantienen pendientes. Esta cobertura
es de planificación, no un porcentaje de funcionalidad implementada.

Decisiones que impiden dar por cerrado el diseño/ejecución:

1. Resolver permisos de Git y red de terminal para instalar, generar locks y
   ejecutar PoC. La guía permite hacerlo en Terminal del Mac; una aprobación de
   negocio no cambia estos permisos del entorno.
2. Aprobar plan T001–T004 antes de implementar negocio. P2 propuesta: SELLER ya
   registrado, sin emails externos y respetando cuota FREE; suprimir P2 requiere
   aceptar explícitamente el recorte. No cambiar la cuota para sortear la tensión.
3. Fijar límites concretos de DTO, paginado y códigos de cuota antes de sus rutas.
4. Confirmar transporte TLS local y probar compatibilidad real del driver. Si
   falla el spike, pedir decisión; no introducir SQL procedural/hosting alternativo.
5. Mantener separado el gate local y la validación Hyperdrive remoto autorizada;
   sin esa prueba no afirmar aislamiento del servicio remoto.

Próximo trabajo ejecutable: instalación local con red/permisos → locks → fmt/check/
clippy y ambos builds → HTTP del PoC. Negocio continúa pendiente de aprobación;
002 permanece cerrada.
