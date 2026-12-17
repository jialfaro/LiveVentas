# Cobros, despacho y reportes de T008

T008-A/B amplía la API local de ventas. OWNER y SELLER activos pueden registrar
Yape, Plin, transferencia o efectivo en céntimos PEN. Los recibos son registros
internos manuales con referencia opcional, operador, fecha y saldo resultante.
El orden de locks serializa los cobros y el despacho. Con saldo cero se puede
preparar, despachar y entregar, o entregar directamente desde preparación.
Los reintentos devuelven el recibo o la transición original.

El resumen usa el día calendario de Lima y cuenta ventas por fecha del pedido
y cobros por fecha del recibo. El CSV privado exporta por páginas del mismo día
con UUID, alias, fecha UTC, canal, etapa, moneda y montos. Excluye datos de
contacto y antepone un apóstrofo a prefijos que una hoja de cálculo interpreta
como fórmulas.

## Archivos principales

- `crates/domain/src/{settlement,report_day}.rs` y
  `crates/application/src/{settlement,reports}.rs` contienen las reglas de saldo,
  transiciones, fechas y serialización CSV.
- `crates/persistence/src/sales/{settlement,reports}.rs` y
  `supabase/migrations/202612170004_order_operations.sql` aplican transacciones,
  historial inmutable, claves foráneas compuestas y RLS al registro operativo.
  El SHA-256 de la nueva migración es
  `3472574d15630f546a4816c0eb682ad5fb087cf981fd0e7b8a31b37f2c4c2915`.
- `apps/api/src/sales/{settlement,reports}.rs`,
  `crates/contracts/src/sales.rs` y `contracts/openapi.json` exponen recibos,
  transiciones, resumen y exportación. El detalle de pedido muestra saldo
  vigente y la creación conserva su respuesta inicial al repetir la clave.
- `crates/persistence/tests/sales.rs` y `tests/foundation/tests/sales.rs`
  verifican PostgreSQL y HTTPS real. `xtask/src/postgres.rs` registra la
  migración y comprueba el acceso privado desde Data API.

## Verificación

- Las pruebas de dominio y aplicación cubren cobros positivos dentro del
  saldo, etapas, fechas válidas y texto CSV. Pasaron formato, Clippy por
  targets nativo y Worker Wasm, condición de desarrollo local y guardas del
  repositorio. El contrato OpenAPI pasa con 26 rutas y 32 operaciones.
- Las 30 pruebas PostgreSQL en un stack vacío pasaron. En ventas se verificó
  un solo ganador en carreras de cobros y etapas, rollback de auditoría,
  inmutabilidad, reintentos, aislamiento, revocación y el corte exacto de día
  en Lima. El importe de un pedido creado ayer puede contar como cobro de hoy.
- Los tres escenarios HTTPS de ventas pasaron. Cubren CSRF, roles, historial,
  saldo, cuota FREE y CSV con MIME, paginación, alias neutralizado y acceso
  restringido.
- `cargo xtask verify-clean-foundation` terminó con código 0 en
  `liveventas-clean-14d05f22`. También pasaron los builds de Trunk y del
  Worker Wasm, Auth, tiendas, catálogo, transmisiones, navegador de 001/002
  y limitación por abuso.
- `cargo xtask test-data-api` confirmó que 23 tablas privadas quedan fuera
  de la Data API. `cargo xtask migrate-foundation` verificó los hashes de las
  seis migraciones en el stack habitual.

La suite completa alcanzó el límite de solicitudes de Auth durante un alta
sintética en la regresión de tiendas. Wrangler guarda el contador en disco
entre arranques. El ejecutor local asigna a cada grupo un directorio de estado
nuevo y conserva los límites y la prueba dedicada de abuso.

Quedan T008-C, la interfaz Leptos de operación, y T008-D, su verificación en
navegador móvil y escritorio y el gate de la vertical. CI Linux sigue
pendiente por la incidencia de facturación. El incremento mantiene Rust
Full Stack, migraciones aditivas y ejecución con infraestructura local.
