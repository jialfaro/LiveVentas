# Evidencia — persistencia T005

Fecha: 2026-12-17. Rama: 002-catalog. Continúa la entrega de dominio 1274e81.
Rust Full Stack, desarrollo local y datos sintéticos exclusivamente. CI remoto
continúa diferido por facturación según instrucción del propietario. Sin nuevos
servicios, dependencias, secretos solicitados ni cambios de hosting/ADR/constitución.

## Alcance entregado

Completados T005-B/C/E/F/I/J; permanecen G/K (API/contratos), T006 y gate 002.
Spec Kit: `check-prerequisites.sh --json --require-tasks --include-tasks`, con
SPECIFY_FEATURE=002-catalog y SPECIFY_FEATURE_DIRECTORY=specs/002-catalog, exit 0.
Leídos los documentos vinculantes y el diseño activo. No hay checklists de revisión
ni extensions.yml/hooks que bloqueen o requieran ejecutar comandos adicionales.

Archivos principales:

- `crates/application/src/catalog.rs`: puerto y comandos con valores de dominio
  validados, actor del servidor y proyecciones internas sin DTO HTTP privilegiado.
- `crates/persistence/src/catalog.rs`: alta de producto/variante o variante de
  producto existente, activación/desactivación y ajuste, transacciones completas.
- `supabase/migrations/202612170001_catalog.sql`: products, variants, inventory,
  stock_movements, customers y catalog_requests, FORCE RLS/FK compuestas/grants
  de columnas e historial inmutable. Clientes solo tiene la base de seguridad;
  su normalización/casos de uso/API/UI corresponden a T006.
- `crates/persistence/tests/catalog.rs` y `tests/support/mod.rs`: 12 pruebas nuevas
  sobre PostgreSQL real con TLS. Helpers administrativos solo en tests y proyectos
  loopback conocidos, tiendas UUID nuevas con propietario sintético verificado.
  Las fixtures de SELLER usan PRO y active_members=2; cuota de variantes usa FREE
  sin añadir miembros de más. Sin datos o credenciales de usuarios reales.
- `xtask/src/postgres.rs`: ledger para migración 3, replay por hash y Data API
  extendida a catorce tablas; se reutiliza el nombre migrate-foundation.
- `xtask/src/clean.rs`: tres SQL presentes antes del primer start, migración Rust
  y suites 001+catálogo en un stack vacío, sin reset del habitual.
- `.github/workflows/ci.yml`: incluye --test catalog en el job PostgreSQL; workflow
  continúa manual, con límites y sin deploy. **No se ejecutó Actions**.

## Integridad y autorización

Solo OWNER activo escribe catálogo/stock. RLS permite lectura a miembros activos
y alta de cliente a OWNER/SELLER; sin membresía, sin contexto o con membresía
inactiva no hay datos. No grants operativos a anon/authenticated/PUBLIC, ni UPDATE
de planes, reserved o identificadores. No DELETE de variantes o historial.

El advisory lock por tenant serializa alta/reactivación/desactivación antes de
contar variantes activas y leer límite del plan. FREE=20. Inventario se bloquea
FOR UPDATE; antes se bloquea la variante FOR SHARE para serializar desactivación.
El cálculo usa InventoryBalance/checked_add en Rust. Movimiento, auditoría y
snapshot idempotente se confirman con el stock o se revierten juntos.

begin_identity fija READ COMMITTED de forma explícita antes del SET LOCAL de
identidad. Así el conteo tras el lock observa commits anteriores aunque una
conexión tenga default repeatable read. Prueba con ese default y reintentos
concurrentes incluida. Cada reintento verifica rol/membresía antes de leer el
snapshot; mismo payload devuelve el original, otro payload Conflict. Hash SHA256
sobre campos normalizados con longitud prefijada; los UUID de resultado nuevos
no modifican la identidad de la intención del cliente.

Failpoint solo feature test-support, después de escribir y antes del ledger;
no se activa en el Worker ni hay parámetro HTTP que lo controle. Errores DB se
mapean a StoreError sin publicar SQL, detalles, tokens o credenciales.
No procedimientos SQL de negocio ni mocks como persistencia real.

## Pruebas primero y comandos

Primero, la prueba de metadatos falló (exit 101: no había tabla catalog); después,
las pruebas de comportamiento no compilaban (E0432) por puertos/adaptador ausentes.
Se añadieron implementación y DDL y se ejecutaron las suites reales. La primera
pasada de Clippy del harness detectó un bucle de un elemento: se consolidó el
recorrido de migraciones 2/3 sin editar sus SQL ni suprimir el lint.

Usar CARGO_HOME=$PWD/.tools/cargo, RUSTUP_HOME=$PWD/.tools/rustup y PATH local
según quickstart. Comandos finales y evidencia observada:

| Comando | Resultado |
|---|---|
| cargo xtask check-local-stack | exit 0; DB/gateway/correo sanos y solo 127.0.0.1 |
| cargo xtask migrate-foundation (aplicación y repetición) | exit 0; tres versiones y hashes coinciden, sin repetir DDL |
| cargo test --locked --offline -p liveventas-persistence --features native,test-support --test catalog | exit 0, 12 tests finales |
| cargo test --locked --offline -p liveventas-persistence --features native,test-support --test rls --test onboarding --test catalog | exit 0; versión inicial 11 catálogo + 2 onboarding + 1 RLS; versión final de las tres suites repetida en stack limpio: 12+2+1 |
| cargo xtask test-data-api | exit 0; JWT A/B positivos en Auth y 14 tablas no expuestas mediante Data API |
| cargo check --locked --offline -p liveventas-persistence --no-default-features --features worker --target wasm32-unknown-unknown | exit 0 |
| cargo clippy --locked --offline -p liveventas-persistence --no-default-features --features worker --target wasm32-unknown-unknown -- -D warnings | exit 0 |
| cargo clippy --locked --offline -p liveventas-persistence --features native,test-support --all-targets -- -D warnings | exit 0 |
| cargo clippy --locked --offline -p liveventas-application --all-targets -- -D warnings | exit 0 |
| cargo clippy --locked --offline -p xtask --all-targets -- -D warnings | exit 0 |
| cargo test --locked --offline -p liveventas-domain -p liveventas-application -p xtask | exit 0; dominio 16, xtask 4; application sin unit tests |
| cargo fmt --all -- --check; cargo xtask check-repository; git diff --check | exit 0 |
| cargo xtask verify-clean-foundation | exit 0; stack nuevo final liveventas-clean-9208e482, 15 tests DB y regresión HTTPS/Auth/tenancy/E2E/abuso |

Casos nuevos: esquema/RLS/grants; contexto transaccional y SELLER; FK/constraints e
historial inmutable; alta/replay/duplicados y producto ajeno; FREE/cupo concurrente;
físico 5/reservado 3 rechaza -3 y acepta -2; overflow/cero; retiros concurrentes;
fallos sin efectos parciales; membresía revocada antes del replay; reintentos
concurrentes; invisibilidad de las seis tablas; alta y reactivación compiten por
el mismo último cupo. No se atribuyen a un test SQL resultados HTTP de 002.

El stack nuevo se comprobó vacío antes del DDL (sin esquema ni roles propios).
Aplicó tres migraciones por Rust con SHA; no autoaplicación CLI. Dentro ejecutó:
RLS/TLS, onboarding y catálogo, Trunk release, worker-build release con
worker/local-development, Auth real, tenancy, E2E Chrome desktop/390 px con
latencia y abuso. Todo exit 0. Config dev restaurada, servidores de test detenidos,
stack temporal detenido con volúmenes conservados. Primer ensayo aislado
liveventas-clean-3f7faed7 también pasó; la repetición final incorporó fixtures
coherentes y la prueba adicional de alta vs reactivación.

Hashes inmutables comprobados:

- 202612160001_foundation.sql: 33af5aee59de8aa2bdeb9067125febed419cfac77be5103b1fd7988b215b2b7c
- 202612160002_tenancy_capacity.sql: 1da55c0634087ca8ec8b984adf4aa1a1928dd05be15bb2cefc5d027b695c8d62
- 202612170001_catalog.sql: 18f57c5d3a1c52c4d2359085101e72f2c3da7ccd73a0454272e29e02ff99cdea

## Pendiente y límites

Siguiente: T005-G/K, DTO/OpenAPI y handlers autenticados de catálogo/ajustes con
pruebas HTTP negativas. Después T006: clientes y UI responsive. No hay nuevas
rutas activadas ni cambios visibles del catálogo en la app todavía. Gate 002 no
cerrado y 003 no iniciada. No se repitieron componentes Wasm, routing HTTP ni
audit: no cambian esas superficies ni el lockfile en este incremento. CI Linux y
Hyperdrive remoto siguen pendientes; pruebas locales no certifican despliegue.
