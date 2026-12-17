# Plan de implementación: 001-foundation

Fecha inicial: 2026-12-16. Estado: **T001–T004 verificadas localmente; CI Linux parcial, nuevo run bloqueado por cuenta GitHub**.
Spec canónica: [spec.md](spec.md). Backlog conservado: [T001–T004](../../docs/backlog.md).
Rama: `001-foundation`, sincronizada con `origin/001-foundation` en
`https://github.com/jialfaro/LiveVentas`. Commit y push autorizados por el propietario.

## Aprobación y alcance autorizado

El propietario aprobó este plan el 2026-12-16 mediante «Aprueba el plan 001».
Queda autorizado avanzar T001–T004 dentro de 001 respetando su orden y gates:
primero entorno/compilaciones y spike de persistencia/seguridad, después los casos
de uso dependientes. No se requiere repetir la aprobación del mismo plan.
La aprobación no declara superadas pruebas pendientes ni permite omitirlas.
No incluye cloud, pagos, despliegue, commits, push, cambios de remoto ni fase 002.
Las decisiones de detalle que el plan identifica como abiertas siguen abiertas;
no se cambian cuotas ni ADR por esta aprobación.

## Resultado de esta sesión

Actualización 2026-12-17: el intento 3 sí ejecutó CI. Native pasó; postgres-local
falló en el primer arranque. Se reprodujo el fallo con los SQL presentes y se
corrigió la autoaplicación de la CLI, manteniendo el ejecutor transaccional Rust.
La nueva prueba limpia completa pasa localmente. Corrección 64eb8ce publicada;
run 49981716978 bloqueado por cuenta antes de iniciar jobs. Native y wasm del
intento anterior pasaron; se requiere PostgreSQL Linux sobre el commit corregido.
Ver [ci-linux.md](ci-linux.md). Gate abierto y 002 sin iniciar. El registro previo
de bloqueo administrativo se conserva como histórico, no como estado vigente.

Revisión vigente: [gate-review.md](gate-review.md). Se unieron las historias del
mismo repositorio sin alterar el árbol T004 ni documentos base. El propietario
autorizó integrar main y CI gratuito; main actualizado por avance directo. GitHub
rechazó iniciar los tres jobs por bloqueo de facturación de la cuenta, sin ejecutar
pasos. CI Linux no validada, gate abierto y 002 sin iniciar. No se cambió billing.

Estado vigente T004: [evidencia local](session-t004.md). Auth real HTTPS, código de
correo, cookies HttpOnly/CSRF, refresh concurrente, onboarding atómico/idempotente,
selector y P2 con cuota pasan por API, PostgreSQL y navegador. Otro stack vacío
superó las mismas suites sin reset del habitual. Dos migraciones inmutables
verificadas; CI manual ampliada, no ejecutada en GitHub. Gate local listo para
revisión; no se abrió 002 ni se desplegó. Los estados siguientes son históricos.

Estado vigente T003: [evidencia local](session-t003.md). Conectores nativo/Worker
separados, TLS verificado, migración privada aplicada con ledger inmutable, RLS
A/B y Data API comprobados. Identidades de suites son sintéticas; Auth BFF no
implementado. El proxy Hyperdrive local termina TLS de origen con verify-full;
NoTls de loopback solo en feature local-probe y sin afirmar TLS de ese tramo.
No se validó ni aprovisionó el servicio/pool remoto. T004 y gate 001 pendientes.

Estado vigente: [T001/T002 y evidencia](session-t001-t002.md). Scaffold API/web/DTO
implementado y probado; CI manual sin deploy preparada; auditoría de dependencias
ejecutada con dos advertencias transitivas visibles. Auth/DB de negocio/RLS siguen
pendientes. Los apartados de preparación posteriores conservan su contexto histórico.

Continuación de entorno: puertos Supabase restringidos a 127.0.0.1 mediante una
red bridge dedicada y start con network-id; reinicio solo del proyecto, conservando
volumen PostgreSQL. Nuevo `cargo xtask check-local-stack` verifica bindings, salud
y disponibilidad DB sin claves. Clippy y dos tests del harness pasan. Sin cambio
de arquitectura, hosting o ADR. CI/auditorías y scaffold/componentes siguen pendientes.

Preparación Supabase posterior: CLI 3.6.0 confirmado por el usuario; init local
ejecutado por el agente sin force ni stack experimental. Esta versión genera
`supabase/config.jsonc`, validado sin errores/advertencias por `config validate`.
Se actualiza el nombre del archivo objetivo; no cambia hosting, arquitectura ni
ADR. Configuración sin secretos ni remotos. No se inició el stack ni se implementó
el adaptador o migraciones de T003. Docker 28.0.4 ya confirmado en Terminal.

Actualización posterior: el usuario aportó salida exitosa de los seis casos de
`cargo xtask smoke-http` en Terminal. Routing del PoC verificado en su Mac;
scaffold final, componentes Wasm, DB/Auth/RLS y gate 001 siguen pendientes.
Las referencias siguientes al bloqueo HTTP describen la sesión del agente.

Revisión de arranque del 2026-12-16: el pedido actual se limita a preparar entorno y plan, sin implementar funcionalidades. Se conserva el registro previo de aprobación; no se interpreta como una orden de ampliar esta sesión. Lectura de AGENTS.md, prompt de inicio, README, PRD, dominio, C4, los tres ADR, infraestructura, modelo comercial, backlog, contratos y las cinco specs. Constitución 0.2.0, ADR y spec canónica conservados sin cambios. No se consultó ni modificó ningún remoto en esta revisión.

Entregables: este plan, [investigación](research.md), [tareas](tasks.md), [modelo 001](data-model.md), [contratos](contracts/README.md), [validación prevista](quickstart.md) e [informe real](validation-report.md). Spec Kit usa integración genérica. Git, herramientas locales y lockfiles ya están disponibles; ambos PoC compilan en release y pasan fmt/check/clippy. Se corrigió la invocación Worker de Wrangler mediante xtask. La prueba HTTP está bloqueada por permiso de escucha local; DB/Auth/CI siguen pendientes. No hay negocio, migraciones, deploy, commit ni remoto configurado por esta sesión.

## Alcance

Únicamente fundamentos 001: workspace Rust, UI Leptos CSR, Worker Rust, health y routing same-origin; spike PostgreSQL; autenticación REST mediante BFF; creación atómica de tienda + OWNER + FREE; selección de tiendas; aislamiento, roles y pruebas. Las historias P1 y P2 se mantienen referenciadas en la spec original, sin generar otra spec.

P2 aprobado por el propietario al continuar T004: alta restringida por UUID de un
SELLER ya registrado, sin correo ni invitaciones externas y con cuota transaccional.
FREE admite un miembro, incluido OWNER; por tanto no admite otro SELLER. Fixtures
con capacidad mayor solo en BD local sintética. No permite cambiar planes o roles.

No incluye catálogo, stock, ventas, reservas, cobros, dashboard, panel `/admin` ni CLI de operador. Se preservan sus límites arquitectónicos; no se crean implementaciones vacías de fases futuras. Stock y reservas requerirán tests primero al abrir sus verticales, después de sus gates.

## Contexto técnico

| Aspecto | Propuesta y estado |
|---|---|
| Lenguaje | Rust para toda aplicación, integración, pruebas y automatización propia |
| Toolchain | Rust/Cargo 1.100.1 y Rustup 1.29.3 locales verificados; fmt/check/clippy y builds release de ambos PoC pasan |
| Targets | Host nativo para core/harness; `wasm32-unknown-unknown` para browser y Worker por separado |
| UI | Leptos CSR + leptos_router, Trunk, Fetch con web-sys/gloo; HTML/CSS locales |
| API | workers-rs/worker-build; único Worker con assets estáticos y `/v1` |
| Persistencia | PostgreSQL/Supabase local; tokio-postgres sobre Socket Worker, binding Hyperdrive local |
| Autenticación | Supabase Auth REST desde Rust Worker; verificación de identidad antes de establecer contexto DB |
| Pruebas | Rust nativo, wasm-bindgen-test, HTTP con reqwest, DB real y WebDriver Rust |
| Reproducibilidad | Cargo.lock, pins de dependencias y herramientas, rust-toolchain.toml; no `latest` en CI |
| Límites | Cloud $0, sin deploy; CPU/memoria y tamaño de bundles medidos sin confundir cifras locales con cloud |

Entorno listo para compilación al exportar CARGO_HOME/RUSTUP_HOME/PATH según quickstart. Sin instalaciones adicionales. `doctor` falla en Supabase CLI por telemetría fuera del sandbox; Docker deniega acceso al socket. `smoke-http` falla al conectar con 127.0.0.1:8787. No se inició un servidor en esta revisión. No se han ejecutado pruebas DB, Auth, componentes ni E2E. Runner Wasm, psql y ChromeDriver/GeckoDriver no aparecen en PATH; SafariDriver está presente pero sin sesión WebDriver probada.

Objetivo de rendimiento de esta etapa: medir artefactos release y tiempos locales durante T002, sin atribuirles cumplimiento de cuotas cloud. No se fija una latencia de producto ausente en la spec. Escala de validación: usuarios/tiendas sintéticos A/B, sin piloto real.

Versiones y compatibilidad: [research.md](research.md). La combinación de los PoC ya compila a Wasm; eso no valida conexión PostgreSQL, RLS, Auth ni Hyperdrive. Wrangler/Node son tooling oficial externo; npm no administra el frontend ni ejecuta lógica propia.

## Comprobación constitucional y decisiones abiertas

| Control | Estado antes y después del diseño |
|---|---|
| Constitución existente | 0.2.0 original recuperada sin enmiendas; diseño revisado contra sus siete principios |
| Rust exclusivo y vertical 001 | Conforme al diseño; pendiente de comprobar sobre código futuro |
| ADR-001 y ADR-002 | Sin cambios; selección de runtime y aislamiento sujetos al spike |
| Transacciones Rust, SQL declarativo, DB privada | Diseñado; pendiente de ejecución en T003 |
| Sin infraestructura/remotos/deploy | Cumplido en esta sesión |
| Alta SELLER y límite FREE | Decisión pendiente; opciones explícitas en alcance |
| Gate local frente a Hyperdrive remoto | Pruebas locales obligatorias; prueba del servicio remoto pendiente de autorización específica antes del piloto |

Se ejecutó el setup oficial `speckit-plan` sobre la spec existente, se resolvieron templates y se realizó investigación documental. La alineación constitucional es documental; los gates ejecutables siguen pendientes. No se declara cerrado 001 ni superada la compatibilidad por compilar. Si hace falta cambiar hosting, añadir procedimiento de negocio SQL o incumplir aislamiento, detener y presentar ADR para aprobación; este plan no autoriza ninguna alternativa.

## Arquitectura hexagonal y DDD

Dependencias de compilación: `application -> domain`; adaptadores `persistence -> application/domain`; `api -> application/persistence/contracts`; `web -> contracts/ui`; `ui -> contracts` solo si necesita DTO públicos. `domain` no depende de HTTP, Leptos, Worker, DB ni DTO. Los contratos no importan entidades internas. El harness valida estos límites con metadata Cargo.

El contexto 001 es Identity & Tenancy con una proyección mínima de Billing: plan FREE y capacidad de miembros. `Tenant`, membresía y reglas de autorización pertenecen al dominio; los casos de uso coordinan los puertos de Auth y transacción. UUID y tiempo provienen de puertos/adaptadores cuando se generan; no dependen del DOM en el core.

El puerto transaccional debe permitir confirmar juntos tenant, OWNER, suscripción, idempotencia y auditoría. Evitar un repositorio que oculte commits separados. Worker usa futures locales y Socket compatibles; el adaptador nativo de pruebas habilita su runtime y TLS por target. No exigir `Send` o Tokio multihilo a futures del Worker.

Preparación existente: Cargo.toml, Cargo.lock, rust-toolchain.toml, `.cargo/config.toml`, xtask Rust, PoC web/worker en `spikes/001-compatibility`, tooling oficial aislado con lock npm y Spec Kit. Los PoC no son los adaptadores de producción.

Estructura objetivo, **parcialmente creada**; domain/application/persistence/ui se
añadirán al tener comportamiento concreto en las tareas siguientes, sin stubs:

```text
Cargo.toml                       # workspace, resolver, dependencias fijadas
Cargo.lock
rust-toolchain.toml
.cargo/config.toml               # alias cargo xtask; sin target global Wasm
.gitignore
.env.example                     # nombres y placeholders
apps/
  web/                          # paquete liveventas-web; feature browser
    Cargo.toml
    Trunk.toml
    index.html
    src/{main.rs,routes.rs,auth.rs,tenants.rs}
    tests/components.rs
  api/                          # paquete liveventas-api; feature worker
    Cargo.toml
    wrangler.toml               # config, no lógica JS
    src/{lib.rs,http.rs,auth.rs,tenants.rs}
crates/
  domain/                       # liveventas-domain
  application/                  # liveventas-application; casos de uso/puertos
  contracts/                    # liveventas-contracts; DTO serde públicos
  persistence/                  # liveventas-persistence; features worker/native
    src/{lib.rs,worker.rs,native.rs,transactions.rs}
    tests/{transactions.rs,rls.rs,onboarding.rs}
  ui/                           # liveventas-ui; feature browser
tests/foundation/               # crate liveventas-foundation-tests, Rust nativo
  tests/{http.rs,auth.rs,tenancy.rs,e2e.rs}
xtask/                         # doctor, arquitectura, builds, suites y evidencia
supabase/
  config.jsonc                  # generado por Supabase CLI 3.6.0
  migrations/                  # DDL, RLS, grants; sin negocio procedural
contracts/openapi.json          # solo endpoints implementados de 001
.github/workflows/ci.yml         # checks con límites, sin deploy
```

## Orden de implementación propuesto

| Tarea del backlog | Entregable | Gate de salida |
|---|---|---|
| T001 | Constitución resuelta, Git solo local, integración Spec Kit revisada, toolchain/workspace, harness Rust y CI mínima | Pins, metadata y checks nativos; sin commits automáticos |
| T002 | Leptos/Trunk y Worker compilados; health JSON, assets y rutas SPA mismo origen | Compilación Wasm de ambos, HTTP real y recarga de SPA |
| T003 | Spike Socket/PostgreSQL; migraciones privadas, fixtures, transacciones y RLS | Rollback, aislamiento A/B, reutilización de conexión, constraints y Data API denegada |
| T004 | Auth REST, cookies/CSRF, onboarding idempotente, selector y RBAC; P2 según decisión | Suites reales de auth, DB, HTTP, componentes y E2E; documentación reproducida |

tasks.md conserva los cuatro IDs del backlog y desglosa sus pasos y evidencias sin reasignar T005+, que pertenecen a otras verticales. Orden secuencial T001 → T002 → T003 → T004. No comenzar T004 si falla el spike de T003.

## Estrategia de seguridad comprobable

- BFF valida usuario con Supabase `/auth/v1/user` antes de usar su UUID; el cliente no establece identidad, OWNER, plan ni contexto SQL. Sesión sin renovación válida: 401. Fallo de proveedor: error controlado, nunca autorización por defecto.
- Tokens solo en cookies HttpOnly; Secure en HTTPS, SameSite y Path explícitos. No tokens en respuestas DTO, bundle, URL, almacenamiento browser ni logs. Probar refresh rotativo, concurrencia, expiración y logout. Logout invalida renovación y elimina cookies; no prometer revocación instantánea de un access JWT ya emitido sin comprobar ese mecanismo.
- CSRF comprobado en todas las mutaciones, incluidas auth; validar origen y token ligado a sesión/contexto previo al login. `SameSite` es una capa adicional. HTTPS local deberá probar las cookies Secure: una prueba HTTP aislada no basta.
- Transacción explícita Rust; contexto local parametrizado con identidad verificada; membresía activa revalidada en DB. La ausencia de contexto deniega acceso. Un rol DB de runtime no puede ser propietario, superusuario ni BYPASSRLS, administrar roles, migrar ni adoptar el rol migrador.
- Esquema operativo privado fuera de Data API, grants mínimos, RLS y FK compuestas donde ambos extremos pertenecen a tenant. Globales Auth/plans no se tratan como tenant-owned. Bootstrap OWNER y policies de membership se prueban sin recursión, sin `SECURITY DEFINER` ni elevar el rol.
- Idempotencia de alta se liga al usuario verificado antes de existir tenant; misma clave/cuerpo devuelve resultado previo, cuerpo distinto 409. Rollback elimina todos los efectos. Rutas no visibles devuelven error sin datos ajenos.
- Cuota de miembros se bloquea y comprueba en la misma transacción de cualquier alta disponible. PRO/BUSINESS en fixtures no habilitan compra ni cambio de plan desde UI.

## Harness Engineering y evidencia

`cargo xtask` orquesta herramientas oficiales, perfiles por target, fixtures sintéticas, migraciones locales, HTTP y E2E; no scripts propios shell/JS/Python. Los comandos CI son declarativos. El harness comprueba límites de capas, código propio permitido, configuración sin deploy y contratos OpenAPI. Las suites DB/HTTP deben fallar si falta un servicio requerido, no pasar omitiendo tests.

Cada ejecución guarda comando, versiones, target, código de salida, duración y resumen sin credenciales. Artefactos locales ignorados por Git, informe resumido en esta spec. CI: permisos de lectura, timeout, concurrencia y retención acotados; pines de acciones y herramientas; auditoría de dependencias y secretos exigida por la constitución IV. No configurar proveedor, token cloud ni job de deploy.

## Definition of Done de 001

1. Constitución ratificada y sin conflicto con ADR; decisiones P2 registradas. Todos los checks del target correspondiente pasan con dependencias bloqueadas.
2. Trunk produce Wasm de UI; worker-build produce Worker ejecutable en wrangler local. La UI es usable en español en viewport móvil y escritorio.
3. `/v1`, health, API desconocida y método inválido responden JSON con status apropiado aun navegando directamente; rutas SPA válidas recargan y los assets faltantes no se confunden con respuestas API.
4. Auth real local: login, refresh, expiración no renovable, token falso, CSRF, logout y flags Secure/HttpOnly probados. Navegador no recibe tokens accesibles a Rust UI.
5. Alta crea exactamente un tenant, OWNER y FREE con auditoría e idempotencia atómicas. Pruebas repetidas y concurrentes no duplican; fallo intermedio deja cero efectos parciales.
6. A/B por API y DB directa: sin contexto, contexto anterior tras commit/rollback/error, usuario no miembro, membresía inactiva y referencias cruzadas son denegados. Rol runtime y grants inspeccionados por tests. Data API no expone tablas operativas.
7. SELLER no administra roles ni planes; P2, si aprobado, respeta cuota y no envía mensajes. Identidad multitienda selecciona solo membresías activas.
8. OpenAPI validada y consistente con DTO/respuestas reales; errores, UUID, UTC y paginado cubiertos. Logs/evidencia sin JWT/PII.
9. CI localmente reproducible sin deploy, migraciones sobre DB local vacía y README seguido desde cero. No usar reset destructivo sobre DB existente.
10. Evidencia real por suite y lista explícita de pendientes. La validación del pool Hyperdrive remoto **no se infiere del local**: se exige antes del piloto con autorización cloud separada. Si se considera necesaria para cerrar 001, el gate queda bloqueado hasta esa decisión; nunca se declara aprobado implícitamente. No abrir 002 sin gate 001 aceptado.

Comandos y criterios observables: [quickstart.md](quickstart.md). Los PoC compilan y Wrangler completa su custom build; esta sesión no puede abrir el puerto local para verificar HTTP. La aplicación de negocio y sus gates siguen pendientes. El código propio actual es Rust técnico sin funciones de negocio.
