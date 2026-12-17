# Evidencia — inicio 002 / núcleo T005

Fecha: 2026-12-17. Rama: 002-catalog. Solo desarrollo local Rust Full Stack,
sin despliegue, recursos cloud, datos reales ni nuevas dependencias.

## Decisión y alcance de la sesión

El propietario pidió continuar mientras se resuelve la facturación de Actions.
El gate funcional local de 001 ya tenía evidencia ejecutada de A/B, login y alta;
se registra su aceptación para avanzar, conservando CI Linux pendiente en
[gate 001](../001-foundation/gate-review.md) y su [registro CI](../001-foundation/ci-linux.md).
No se reintentó CI ni se cambió billing, hosting, constitución o ADR.

Leídos AGENTS, README, constitución, prompt inicial, PRD, arquitectura, ADR,
backlog/planes comerciales/infraestructura, contrato base y specs. Se reutiliza
Spec Kit instalado: CLI/integración generic 1.2.2.dev0. `rustc --version` devuelve
1.100.1, `cargo --version` 1.100.1, targets aarch64-apple-darwin y
wasm32-unknown-unknown instalados.

Se ejecutaron los scripts oficiales `setup-plan.sh --json`, `setup-tasks.sh --json`
y `check-prerequisites.sh --json --require-spec --require-tasks --include-tasks`
con SPECIFY_FEATURE=002-catalog y SPECIFY_FEATURE_DIRECTORY=specs/002-catalog.
Todos exit 0. La comprobación final enumera research/data-model/contracts/
quickstart/tasks. No existe extensions.yml; sin hooks que ejecutar. Los scripts
son los oficiales existentes, no automatización propia en otro lenguaje.

Diseño generado: plan, research, data-model, contrato previsto, quickstart y tasks;
se detallan tres historias dentro de la spec existente. Revisión de cobertura:

| Requisito | Tareas que lo verifican/implementan |
|---|---|
| FR-001 catálogo | T005-D/E/F/G, T006-A |
| FR-002 búsqueda/disponible | T005-G/H, T006-A |
| FR-003 desactivación/cuota | T005-C/E/F/G, T006-A |
| FR-004 balance/movimiento | T005-H/I/J/K, T006-B |
| FR-005 roles/idempotencia | T005-B/E/F/G/I/J/K, T006-D/E |
| FR-006 clientes | T006-C/D/E/F |
| FR-007 seguridad/aislamiento | T005-B/C/E/G/I/K, T006-D/H |
| FR-008 UI/contratos | T005-G/K, T006-A/B/E/F/G/H |

20 pasos en total: setup 1, fundamentos 2, US1 5, US2 5, US3 4, cierre 3.
Completos solo **T005-A, T005-D y T005-H**. T005/T006 y gate 002 incompletos.
Las tablas y rutas documentadas son diseño, todavía no implementación. No se
escribió/aplicó una migración ni se modificó el API/UI existente.

## Código entregado y pruebas primero

`crates/domain/src/catalog.rs`: SKU trim/ASCII mayúsculas y alfabeto acotado,
precio PEN i64 no negativo, nombre y etiquetas Unicode con límites/sin controles.
`inventory.rs`: constructor de balance que garantiza físico >= reservado >=0,
disponible derivado, ajuste inmutable con checked_add y motivo validado.
Los campos privados impiden saltar sus constructores desde consumidores Rust.
No hay orquestación DB, autorización o reserva implementada en estos tipos.

Primero se escribieron `crates/domain/tests/catalog.rs` e `inventory.rs`:
`cargo test --locked --offline -p liveventas-domain --test catalog --test inventory`
falló con exit 101/E0432 por módulos todavía inexistentes. Después se añadieron
los tipos y pasaron las pruebas. Son tests del comportamiento: límites de
reservado, negativos, cero, overflow y normalización, sin mocks de persistencia.
Un caso recorre 11,781 combinaciones pequeñas de físico/reservado/delta; no es
prueba de concurrencia DB ni reemplaza la integración pendiente.

Todos los comandos Cargo usan CARGO_HOME=$PWD/.tools/cargo,
RUSTUP_HOME=$PWD/.tools/rustup y PATH local según quickstart.

| Comando ejecutado tras implementación | Resultado |
|---|---|
| cargo fmt --all; cargo fmt --all -- --check | exit 0 |
| cargo test --locked --offline -p liveventas-domain | exit 0: 2 tenancy + 5 catálogo + 9 inventario = 16 tests |
| cargo clippy --locked --offline -p liveventas-domain -p liveventas-application --all-targets -- -D warnings | exit 0, nativo |
| cargo check --locked --offline -p liveventas-domain -p liveventas-application --target wasm32-unknown-unknown | exit 0 |
| cargo clippy --locked --offline -p liveventas-domain -p liveventas-application --target wasm32-unknown-unknown -- -D warnings | exit 0 |
| cargo test --locked --offline -p liveventas-api -p liveventas-application -p liveventas-contracts -p xtask | exit 0: API 4 + xtask 4, application/contracts sin unit tests |
| cargo xtask check-repository | exit 0: lenguaje, capas, archivos de entorno y patrones conocidos de secretos |
| git diff --check | exit 0 |

Total: **24 tests nativos aprobados**, 14 nuevos. No cargo test --workspace.
No nuevas pruebas browser/HTTP/DB, builds Trunk/Worker o audit en esta sesión:
el cambio de código se limita al dominio portable y no cambia dependencias,
rutas ni esquema. Las suites completas 001 conservan la evidencia de su entrega,
no se atribuyen a esta ejecución. Nuevas suites reales forman parte de T005-B+.

Migraciones inmutables comprobadas con shasum -a 256:

- 202612160001_foundation.sql: 33af5aee59de8aa2bdeb9067125febed419cfac77be5103b1fd7988b215b2b7c
- 202612160002_tenancy_capacity.sql: 1da55c0634087ca8ec8b984adf4aa1a1928dd05be15bb2cefc5d027b695c8d62

## Próxima entrega

T005-B/C: integración PostgreSQL real y nueva migración catalog con RLS/FK/grants,
y luego puertos/transacciones/contratos API. La cuota usa mutex advisory por tienda
para no conceder UPDATE sobre subscriptions; ajustes bloquean inventory. No
activar rutas antes de sus pruebas de rechazo. Fotos siguen aplazadas. Mantener
003 cerrada y CI remoto pendiente hasta que el propietario confirme desbloqueo.
