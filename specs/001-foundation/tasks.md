# Tareas — 001-foundation

Fecha: 2026-12-16. Spec: [spec.md](spec.md); plan: [plan.md](plan.md).
Organización derivada de la plantilla `tasks-template` resuelta mediante el setup
oficial de Spec Kit 1.2.2.dev0. Se conservan los IDs T001–T004 del backlog; los
pasos numerados dentro de cada tarea no crean IDs que colisionen con T005–T014.

**T001–T004 verificadas localmente; gate funcional local aceptado para continuar
002 el 17-12-2026 por indicación del propietario. CI Linux sigue pendiente.** El plan fue aprobado por
el propietario el 2026-12-16. Negocio, migraciones y operaciones DB quedan
autorizados dentro de 001, sujetos al orden y los gates técnicos del plan.
Los PoC técnicos ya compilan y pasan fmt/check/clippy. El usuario aportó salida
exitosa de las seis comprobaciones de `cargo xtask smoke-http` en Terminal:
health, errores API JSON y rutas SPA del PoC verificados en su Mac. Evidencia
vigente funcional, DB y UI: [sesión T004](session-t004.md). La preparación siguiente
conserva su contexto histórico; pool remoto pendiente antes del piloto.

## T001 — Setup y harness compartido

Preparación posterior: Supabase CLI 3.6.0 confirmado; `supabase init` crea
`supabase/config.jsonc` y `supabase config validate` pasa sin advertencias.
Posteriormente el usuario inició Supabase: cinco contenedores del proyecto
correcto comprobados por el agente, PostgreSQL acepta conexiones con pg_isready.
No se aplicaron migraciones propias. La disponibilidad del stack no demuestra
T003; CI/auditorías de T001 se completaron después, como se detalla abajo. El binding inicial 0.0.0.0
se corrigió con una red bridge dedicada y reinicio sin borrar volúmenes.
`cargo xtask check-local-stack` verifica los tres puertos solo en 127.0.0.1,
salud DB/gateway/correo y pg_isready; sus dos tests y Clippy pasan.
`cargo xtask doctor` pasa con permisos ampliados para telemetría y entorno local;
su fallo histórico de sandbox queda registrado sin confundirse con este resultado.

- [x] T001 Completar entorno reproducible, workspace y CI local en `Cargo.toml`, `rust-toolchain.toml`, `xtask/`, `.github/workflows/ci.yml` y `.specify/`, con evidencia en `specs/001-foundation/session-t001-t002.md`.

1. Conservar constitución original 0.2.0 y spec canónica; comprobar pines y templates
   mediante Spec Kit. Revisar cualquier cambio de alcance con el propietario.
2. Inicializar Git solo local en rama 001-foundation cuando haya permisos. No
   configurar remoto, hacer commit ni push. Preservar archivos existentes.
3. Usar herramientas locales existentes y exportar su entorno según
   `docs/development-environment.md`; instalar solo faltantes necesarios y autorizados.
   Registrar Cargo/Rustup y hashes reales, sin reinstalar herramientas verificadas.
4. Revisar Cargo.lock y lock del tooling Wrangler existentes; usar
   `--locked` y npm ci solo cuando haga falta restaurar tooling. No gestionar UI con npm.
5. Completar `cargo xtask doctor`, comprobación de capas vía metadata Cargo y
   guardas de lenguaje/secretos/configuración. No crear shell/JS/Python propio.
6. Preparar jobs CI por target con permisos de lectura, timeout/concurrencia y
   auditoría de dependencias/secretos; fijar herramientas/acciones. Sin deploy.

Evidencia de salida: toolchain/target verificados, pins y lockfiles reales,
`cargo fmt/check/clippy` del harness, checks de arquitectura y auditoría; CI
configurada y reproducida localmente, sin afirmar un run remoto inexistente.

Preparación ya verificada: Spec Kit genérico OK, constitución original recuperada,
workspace/PoC/harness escritos, Git inicializado en 001-foundation y lockfiles
generados. Rust 1.100.1, target Wasm, Trunk y worker-build comprobados; fmt/check/
clippy y builds release pasan. `doctor` pasó con permisos ampliados para la
telemetría del CLI. Guardas Rust de lenguaje/secretos/capas/configuración,
CI manual con SHA/permisos/timeout/concurrencia configurada y auditoría RustSec ejecutada.
Cargo audit no reporta vulnerabilidades bloqueantes, pero mantiene visibles dos
advertencias unmaintained transitivas: chrono y paste. Sin ignore ni cambios de
framework. CI no ejecutada en GitHub; comandos equivalentes probados en el Mac.

## T002 — Compatibilidad Wasm y transporte same-origin

- [x] T002 Compilar los PoC de `spikes/001-compatibility/` y completar scaffold técnico en `apps/web/`, `apps/api/` y `crates/contracts/`, con health/routing verificados por pruebas Rust en `tests/foundation/tests/http.rs`.

Depende de T001. El PoC técnico y el scaffold 001 están autorizados por el plan
aprobado. No presentar la pantalla técnica como aplicación.

1. Resolver deps y comprobar por separado `liveventas-spike-web` browser Wasm y
   `liveventas-spike-worker` Worker Wasm con `cargo check/clippy --locked`.
2. Construir con Trunk y worker-build. Revisar features con `cargo tree -e features`;
   no introducir Tokio nativo/SSR en el Worker ni Worker en el browser.
3. Ejecutar wrangler exclusivamente local con assets. Verificar `/`, `/prueba` y
   health técnico del PoC; medir bytes de artefactos release y registrar resultados.
4. Crear los paquetes con comportamiento de este incremento: adaptador API, web y
   contratos públicos. Domain/application/persistence se materializan en T003/T004
   al existir reglas/casos de uso; sin paquetes vacíos. UI permanece en apps/web
   hasta necesitar reutilización. Mantener límites de dependencias con metadata.
5. Escribir y ejecutar HTTP tests Rust: `/v1`, `/v1/health`, ruta desconocida,
   método inválido y headers de navegación siempre dan JSON API apropiado;
   rutas SPA válidas recargan y assets se sirven con tipos correctos.
6. Añadir test de componente Wasm mínimo en `apps/web/tests/components.rs`; la
   prueba usa browser real y no solo `cargo check`.

Evidencia de salida: builds release, `wrangler dev --local`, HTTP y componente
Wasm ejecutados; versiones, tamaños y resultados guardados. No certifica DB/Auth.

Avance verificado: check/clippy Wasm de web/worker y ambos builds release pasan.
Se corrigió el custom build de Wrangler para llamar a `cargo xtask build-worker`,
que fija el paquete y ejecuta `worker-build --release . --locked`. El custom build
desde raíz pasa; el smoke HTTP de seis casos pasó en Terminal del usuario.
El agente también validó el scaffold en 8788 con permisos ampliados: nueve casos
HTTP, tres tipos de assets, componente Leptos en Chrome headless y contrato OpenAPI
con parser Rust/referencias locales. El harness arranca/cierra su propio Wrangler.
Builds release, Clippy por target y tests pasan. Ningún login simulado ni negocio.

## T003 — Persistencia y aislamiento (bloquea negocio dependiente)

- [x] T003 Demostrar transacciones y RLS reales mediante `crates/persistence/`, `supabase/migrations/`, `crates/persistence/tests/rls.rs` y suite compartida `spikes/001-postgres/checks/` con PostgreSQL/Supabase local y binding Socket/Hyperdrive local.

Evidencia vigente: [sesión T003](session-t003.md). Nativo y Worker con TLS,
rol runtime no propietario/sin BYPASSRLS, FORCE RLS, A/B, rol/tenant falsificados,
miembro y creador inactivos, rollback de bootstrap, grants, constraints y Data API
con JWT A/B válidos pasan. Sin procedimientos SQL ni cambio de hosting.
NoTls solo en feature local-probe para el tramo loopback del proxy oficial;
origen verify-full y cuatro controles sin/con CA pasan. Conector Worker normal
exige TLS y no habilita local-probe. Pool/caché remoto no certificados localmente.

Depende de T002; la aprobación del plan ya fue concedida. El usuario confirmó
acceso al daemon Docker 28.0.4 mediante `docker info` en su Terminal. El agente
verificó el stack con permisos ampliados: loopback, salud y pg_isready pasan.
Las pruebas funcionales del driver, RLS y transacciones locales también pasaron;
sus comandos, resultados y límites están en la evidencia T003 enlazada arriba.
No reemplazar integración real por mocks ni resetear DB ajena.

1. Verificar CLI Supabase v3 y levantar stack local dedicado cuando esté disponible;
   separar credenciales migrador/runtime. Fixtures exclusivamente sintéticas.
2. Escribir primero pruebas de commit/rollback, consulta tipada/parametrizada y
   contexto A/B tras commit/error/rollback en la **misma conexión reutilizada**.
3. Implementar adaptador Worker sin Tokio runtime nativo y adaptador nativo de tests.
   Usar `query_typed`/ejecución tipada y probar alternativa prepare/query sin caché.
   Verificar transporte TLS real; no declarar que NoTls satisface el requisito.
4. Añadir DDL privado mínimo del [modelo](data-model.md): tenants, memberships,
   plans, subscriptions, audit_events y soporte de idempotencia de onboarding.
   Constraints: `name` no vacío tras trim; `slug` único; TTL positivo y default
   1440; `role IN (OWNER,SELLER)`; UNIQUE `(tenant_id,user_id)`; capacidades y
   `price_minor` enteros no negativos; UUID y timestamps UTC.
5. RLS sin recursión ni SECURITY DEFINER; bootstrap de OWNER no concede acceso
   a tiendas ajenas. Verificar INSERT/UPDATE WITH CHECK y lectura sin contexto.
6. Inspeccionar por tests que runtime no es dueño, superusuario ni BYPASSRLS,
   no hereda migrador ni modifica planes/roles DB. Grants mínimos y esquema fuera
   de Data API; acceso REST directo por anon y usuarios A/B denegado.
7. Probar membresías inactivas, claves compuestas aplicables y rollback sin efectos
   parciales. Probar que no basta con tenant/rol enviado por cliente.

Evidencia de salida: SQL directo y Worker local sobre PostgreSQL real; tests de
roles, aislamiento, rollback y contexto ejecutados. Hyperdrive local no reproduce
pool remoto: registrar validación remota separada pendiente, sin cloud autorizado.
Si falla compatibilidad o seguridad, detener antes de T004 y pedir decisión/ADR;
no RPC de negocio SQL ni cambio automático de hosting.

## T004 — Historias de usuario, contratos y gate 001

- [x] T004 [US1/US2] Implementar y verificar Auth REST, onboarding idempotente, selección de tienda y permisos en `crates/application/`, `crates/domain/`, `crates/contracts/`, `apps/api/src/{auth,tenants}.rs`, `apps/web/src/` y `tests/foundation/tests/{auth,tenancy,e2e}.rs`; resolver P2 antes de cerrar el gate.

Depende de T003; la aprobación expresa del plan ya fue concedida. US1 corresponde a P1 de la spec: OWNER
inicia sesión, crea tienda atómica y selecciona tiendas propias. US2 corresponde
a P2: OWNER añade SELLER existente por UUID, sin invitaciones. El propietario
aprobó expresamente ese flujo y la cuota FREE de un miembro al continuar T004.

Seguimiento incremental verificado; evidencia en [session-t004.md](session-t004.md):
- [x] T004-A Auth REST real, confirmación por código, cookies HTTPS, CSRF y refresh concurrente.
- [x] T004-B Alta atómica/idempotente, listado/selección y aislamiento API A/B.
- [x] T004-C SELLER restringido con cuota bajo lock e idempotencia.
- [x] T004-D UI, OpenAPI, E2E Rust, reproducibilidad y revisión técnica del gate local.

En la revisión inicial no se abrió 002; después el propietario indicó continuar
con CI diferida por facturación: [decisión vigente](gate-review.md). Autorizó integrar main y
CI gratuito. El primer run fue bloqueado por facturación de la cuenta antes de
ejecutar pasos: [revisión y run](gate-review.md). El intento 3 ya ejecutó jobs:
native pasó y falló el primer arranque Supabase. La corrección del ejecutor único
Rust pasa localmente; wasm también pasó en el intento anterior. El nuevo run de
64eb8ce fue bloqueado por cuenta GitHub antes de pasos: [CI Linux](ci-linux.md)
pendiente de validación de PostgreSQL corregido. No reintentar el commit anterior.
Hyperdrive/pool/caché/TLS remoto se prueban antes del piloto con autorización
cloud separada; no se infieren del local. No se modificó billing ni hubo deploy.

| Historia | Orden de trabajo y prueba independiente |
|---|---|
| US1/P1 — Auth | Tests primero de sesión falsa/expirada, cookies Secure/HttpOnly, CSRF incluso login/refresh/logout, refresh rotativo/concurrente y logout. Implementar BFF REST Rust y comprobarlo con Auth local real. Registrar límite de revocación de access JWT |
| US1/P1 — Alta | Tests de creación tenant+OWNER+FREE y auditoría/idempotencia atómicas; reintento igual no duplica, cuerpo distinto 409 y concurrencia deja un resultado. Inyectar fallo intermedio y probar cero efectos parciales |
| US1/P1 — Multitienda | Listado paginado propio, selección de membresía activa, 401 sin sesión; A contra B no obtiene datos; rol/plan/payload malicioso no eleva permisos. RLS y API reales |
| US1/P1 — UI | Español peruano, responsive, foco y teclado, vacío/error/carga, selector y logout. Componentes Wasm y E2E Rust: login→alta→selector→logout, más denegación A/B |
| US2/P2 — SELLER (aprobado) | Propuesta: usuario ya registrado, solo OWNER añade, siempre SELLER, sin invitación externa; capacidad bajo lock y auditoría/idempotencia. FREE+OWNER rechaza segundo miembro. Fixture con plan de capacidad mayor: dos altas por último cupo dejan una. SELLER no administra roles/planes |

1. Fijar límites de DTO/paginación/errores pendientes antes de implementar rutas,
   con tests y `contracts/openapi.json`. No aceptar rol/plan/actor del body.
2. Implementar según las pruebas anteriores y `contracts/README.md`; no métodos
   de operador ni adquisición de planes. Endpoints P2 solo tras resolver decisión.
3. Validar OpenAPI con herramienta Rust y comparar respuestas HTTP reales, DTO,
   cookies y errores. Registrar rollback, token inválido y acceso cruzado.
4. Verificar E2E con driver compatible; si SafariDriver no tiene permiso, reportar
   bloqueo y evaluar ChromeDriver, sin cambiar ajustes del sistema a ciegas.
5. Auditar dependencias y secretos, reproducir setup y migración local desde cero
   sin borrar DB existente; actualizar guía y evidencia real.
6. Revisar todos los criterios de DoD en plan.md. P2 pospuesta no cuenta como
   cumplimiento total sin aceptación del recorte. No abrir 002 antes del gate.

## Registro histórico de arranque: 2026-12-16

Solicitud actual: preparación del entorno y plan, sin implementación funcional.
Se reejecutaron setups oficiales plan/tasks y check-prerequisites sobre la misma
spec, sin init ni duplicados. Integración genérica 1.2.2.dev0 OK, sin hooks de
extensión. Checks Wasm, Clippy del harness y ambos builds release pasan otra vez.
Docker devuelve permiso denegado al socket; no demuestra que el daemon esté apagado.
`doctor` falla en la escritura de telemetría Supabase; `smoke-http` falla por
conexión rechazada. Esas pruebas no pasan ni se sustituyen por mocks.
T001/T002 parciales; T003/T004 pendientes. Ninguna casilla cambia a completada.

## Dependencias, paralelismo y estado

T001 → T002 → T003 → T004 → gate 001. US2 depende de identidad/tenant de US1 y
de decisión de alcance, ya aprobada para P2. T001–T004 tienen evidencia local.
Corresponde revisar el gate de entrega sin saltar pruebas remotas antes del piloto.

Tras T001, las lecturas/revisiones de componentes y contratos pueden hacerse en
paralelo sobre archivos distintos; DB, migraciones y cambios dependientes se
mantienen secuenciales. Esta revisión no delegó trabajo a otros agentes.

Cobertura: T001 setup/harness/seguridad CI; T002 builds/routing/health; T003
transacciones/RLS/roles/grants; T004 todos los criterios funcionales P1 y P2 más
contratos/UI. T001–T004 marcadas por evidencia local; ninguna tarea de 002 iniciada.
