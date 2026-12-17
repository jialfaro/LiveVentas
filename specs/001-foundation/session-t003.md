# Evidencia T003 — PostgreSQL Rust, TLS y RLS local

Estado: **T003 verificada localmente**. T001/T002 conservan sus checks; T004 y
gate 001 pendientes. No se implementó login, cookies, CSRF ni onboarding HTTP.
No se creó infraestructura cloud ni se eligió otro lenguaje/framework/hosting.

## Implementación y límites

- `crates/persistence`: contexto transaccional por UUID recibido del llamador
  verificado; conectores nativo Rustls y Worker Socket/STARTTLS separados por
  target/features. No cliente DB ni entidades privadas en frontend/contracts.
- `spikes/001-postgres`: Worker técnico solo en 127.0.0.1:8790 y suite SQL Rust
  compartida entre nativo y Worker. Identidades fijas sintéticas, nunca del body.
  No es API de negocio ni módulo de producción. Los Workers temporales se cierran.
- Migración declarativa `202612160001_foundation.sql`, aplicada en transacción
  desde Rust con ledger SHA256. Hash conservado:
  `33af5aee59de8aa2bdeb9067125febed419cfac77be5103b1fd7988b215b2b7c`.
  Se verificó su reaplicación sin ejecutar DDL de nuevo; jamás se editó/borró la
  migración después de aplicarla. Fixtures locales en archivo separado.
- Esquema liveventas_private; tablas tenants, memberships, plans, subscriptions,
  audit_events y onboarding_requests. UUID, timestamptz, montos enteros, CHECK,
  unicidad y FK compuestas donde corresponde. Ledger técnico separado de datos.
- Propietario: liveventas_migrator NOLOGIN, sin superusuario/BYPASSRLS. Runtime:
  liveventas_runtime, sin propiedad, superusuario, BYPASSRLS, creación de roles/DB,
  replicación ni membresías de roles privilegiados. Login/clave aleatoria solo
  para el entorno local, fuera de Git. Rol probe independiente para tablas temporales.
- FORCE RLS en cinco tablas operativas/user-owned; plans global solo legible.
  SELECT de membresías propias evita recursión. Políticas verifican membresía
  activa/rol en BD; tenant/role GUC falsificados no autorizan datos ajenos.
- Bootstrap de tenant solo visible a su creador en la transacción inicial mediante
  txid generado por servidor, no editable por runtime. Tras commit exige membresía
  activa; el creador inactivo no conserva acceso por created_by.
- Grants de schema/tablas revocados a PUBLIC/anon/authenticated; Data API no expone
  el esquema ni las seis tablas por public. Sin SECURITY DEFINER, funciones de
  negocio, RPC procedural ni transacciones orquestadas en otro lenguaje.

## TLS: dos recorridos distintos

PostgreSQL comenzó con ssl=off. `prepare-postgres` generó CA/certificado de 30 días
en .tools/postgres-tls, directorio 700, claves 600; instaló solo certificado y clave
de servidor en el volumen DB y activó SSL por recarga. No reset/reinicio del stack,
no cambios en llavero o trust global del Mac. Se conservan los servicios loopback.

El conector Worker directo exige STARTTLS, verifica certificado con el runtime y
confirma pg_stat_ssl.ssl=true; el nativo exige TLS con una RootCertStore explícita
y rechaza hostname distinto. La CA de desarrollo se confía solo al proceso local
Wrangler mediante NODE_EXTRA_CA_CERTS.

Wrangler 4.174.0 introduce un proxy para Hyperdrive local: el origen se configura
con **sslmode=verify-full**. Ese proxy valida el certificado y cifra hasta PostgreSQL.
El tramo interno de loopback Worker→proxy no es TLS; no se presenta como tal.
El conector NoTls para ese tramo está detrás de **local-probe**, fuera de la feature
worker normal. No es configuración de producción ni fallback inseguro hacia DB.
Los cuatro controles pasan: directo y binding rechazan sin CA y aceptan con CA,
con SSL real comprobado en PostgreSQL. El primer intento de doble STARTTLS a través
del proxy falló y se corrigió separando los recorridos, sin relajar verificación.

El binding local no reproduce pool/caché Hyperdrive remoto. Se prueba una conexión
reutilizada con PID estable, no el pool del proveedor. Esa validación y el recorrido
TLS remoto, con caché privada desactivada, quedan para piloto autorizado.
Fuentes: [desarrollo Hyperdrive local](https://developers.cloudflare.com/hyperdrive/configuration/local-development/),
[Socket TLS](https://developers.cloudflare.com/workers/runtime-apis/tcp-sockets/),
[ejemplo Rust versionado](https://raw.githubusercontent.com/cloudflare/workers-rs/v0.9.0/examples/tokio-postgres/src/lib.rs).
También se inspeccionó el proxy y soporte de CA del Miniflare instalado, sin modificarlo.

## Pruebas ejecutadas y resultados

| Comando/escenario | Resultado real |
|---|---|
| Spec Kit check-prerequisites --require-spec --require-tasks --include-tasks | 0; spec 001 y artefactos existentes; sin hooks/checklists adicionales |
| `cargo xtask prepare-postgres` | 0; SSL activo, certificado para 127.0.0.1, rol probe restringido |
| `cargo xtask test-postgres-probe` | 0; cuatro controles con/sin CA directo/binding, parámetros, commit, rollback y contexto limpio después de error |
| `cargo xtask migrate-foundation` | 0; primera aplicación con schema/roles inicialmente ausentes y posteriores comprobaciones de hash; fixtures marcadas sin datos reales |
| `cargo test --locked -p liveventas-persistence --no-default-features --features native --test rls` | 0; una suite contra PostgreSQL real, incluye rechazo de hostname TLS incorrecto y helper begin_identity |
| `cargo xtask test-rls-worker` | 0; misma suite por Worker/HTTP y verificación administrativa de cero tenants residuales del bootstrap revertido |
| `cargo xtask test-data-api` | 0; Auth reconoce JWT A/B, seis tablas dan schema privado no expuesto/ausentes en public; sin sesión y token falso denegados |
| `cargo xtask test-db-constraints` | 0; FK compuesta cross-tenant 23503, unicidad idempotente 23505, monto negativo 23514; todo revertido |
| Clippy `xtask`, `persistence --features native --all-targets`, `persistence --features worker --target wasm32-unknown-unknown`, probe Wasm y foundation-tests | 0, con --locked y -D warnings; native/worker por separado |
| `cargo test --locked -p xtask -p liveventas-api` | 0; cinco tests nativos de regresión |
| `cargo xtask test-http` | 0 final; dos tests con nueve casos HTTP y tipos MIME de assets, incluido nombre con espacio |
| `cargo fmt --all -- --check`, `cargo xtask check-repository` | 0 al verificar código; guardas de lenguaje, secretos conocidos, capas y CI |
| `cargo audit` | 0 sobre 297 dependencias; siguen las dos advertencias unmaintained chrono/paste, sin ignorarlas |
| lsof de 8790 tras suites | 1 sin listener; no quedó Worker de spike abierto |

La suite RLS comprueba A/B, OWNER/SELLER/inactivo y creador revocado, lectura sin
contexto denegada, contexto inválido falla cerrado, tenant y rol OWNER falsificados
sin elevación, permisos de columna/planes/membresías/auditoría, adopción de rol
migrador denegada, CHECK nombre/TTL, alta tenant+OWNER+FREE+audit+idempotencia revertida,
y limpieza tras commit/rollback/error en la misma conexión. No son tests omitidos
por falta de DB: la suite falla si no existen servicios/CA/roles/fixtures.
También compara localmente query_typed y prepare/query con el mismo parámetro que
contiene sintaxis SQL; ambos preservan el valor. No certifica prepared statements
en el pool remoto; el adaptador mantiene query_typed como camino principal.

Para Data API, el harness firma JWT authenticated de 120 segundos para fixtures
locales y confirma primero `/auth/v1/user` 200 con el UUID esperado. No usa esos
tokens como implementación de login. Claves/JWT se mantienen en memoria y headers
por stdin, nunca argv/logs/archivos del repo. No usa service_role en el Worker/API.
Los errores iniciales user_not_found se debían al instance_id/metadata incompletos
de las fixtures: se corrigieron solo usuarios marcados, sin desactivar confirmación
de correo. [Consulta de usuarios de GoTrue](https://raw.githubusercontent.com/supabase/auth/master/internal/models/user.go).

Incidencias corregidas: rol postgres local no era superusuario para ALTER SYSTEM,
por lo que el bootstrap usa supabase_admin únicamente mediante Docker/Unix local;
importación KeyInit en HMAC; cast UUID en prueba de unicidad; tipos String del host
Worker. Una regresión HTTP provenía de un asset adicional con espacio: se codifica
la ruta con url::Url y se conserva ese archivo, sin borrar cambios del usuario.
Las ejecuciones fallidas previas no se cuentan como pruebas aprobadas.

## Reproducibilidad, archivos y siguiente tarea

CI manual ampliada con job postgres-local: CLI Supabase 3.6.0 Linux fijado y
checksum oficial verificado antes de extracción, Docker solo local, TLS, migración,
suites nativa/Worker/Data API/constraints y parada sin --no-backup. **No se ejecutó
en GitHub ni se certifica Ubuntu por los resultados del Mac**. Sin auto-deploy,
credenciales de proveedor, cachés/artefactos de secretos ni gastos contratados.
El nombre supuesto del archivo de checksums dio 404; se consultó el release y se
usó su asset oficial checksums.txt para el pin Linux, sin ejecutar ese binario aquí.

Archivos creados/modificados: Cargo.toml/Cargo.lock; crates/persistence/;
spikes/001-postgres/{worker,checks,fixtures.sql,README.md}; migración SQL 202612160001;
xtask/Cargo.toml y src/{main,foundation,postgres,repository}.rs; .gitignore;
.github/workflows/ci.yml; tooling/checksums/supabase-3.6.0-linux-amd64.sha256;
tests/foundation/{Cargo.toml,tests/http.rs}; README y docs/development-environment;
supabase/README; specs/001-foundation/{plan,tasks,data-model,research,quickstart,
validation-report,session-t003}.md. Claves/certificados/credenciales/artefactos de
ejecución solo en .tools ignorado y volumen local; no se copiaron al informe.

Constitución conserva blob 4e49e41130534de557e6ef66521e7407163ef60b; spec/ADR/hosting
sin cambios. Sin SQL procedural de negocio, datos reales, mensajes externos,
despliegues, commits, push, remotos modificados ni contratación cloud.

Sigue T004: Auth REST BFF con cookies/CSRF, validación de identidad antes del
contexto SQL, onboarding idempotente y selección de tienda. La migración actual
concede mínimos: no UPDATE de idempotencia/membresías; cualquier permiso adicional
del caso de uso debe diseñarse y probarse mediante **otra** migración. P2 y su cuota
de miembros siguen como detalle abierto; SELECT propio de memberships no sirve
como conteo total de miembros. No resolver con BYPASSRLS o credenciales privilegiadas.
Gate 001 aún no se cierra ni se abre 002.
