# Tareas — 003 Ventas rápidas

Generadas a partir de la especificación y la plantilla local de Spec Kit.
Se conservan los IDs del backlog T007/T008. Las casillas representan evidencia
ejecutada en esta rama.

## Preparación

- [x] T007-A Revisar la evidencia de 002 y preparar spec/plan/tasks, modelo, contrato y quickstart en specs/003-live-sales mediante Spec Kit.
- [x] T007-B Escribir pruebas primero en crates/domain/tests/sales.rs y luego tipos en crates/domain/src/sales.rs. Carrito ordenado, máximo 20, cantidades positivas, variantes únicas, inventario reservado protegido y aritmética PEN comprobada.

## US1 — Transmisión

- [x] T007-C [US1] Crear migración aditiva 202612170002_live_sessions.sql y pruebas Rust en crates/persistence/tests/live.rs. Verificar RLS, grants, contexto reutilizado, inicio/cierre por OWNER/SELLER, auditoría, concurrencia e idempotencia.
- [x] T007-D [US1] Exponer inicio/listado/cierre en apps/api/src/live.rs, DTO y OpenAPI. Validar HTTPS, CSRF, rol, paginación y cruces de tienda en tests/foundation/tests/live.rs.

## US2 — Checkout

- [x] T007-E [US2] Definir migración aditiva para orders/order_items, cuota mensual Lima y ledger en supabase/migrations. Cubrir contexto servidor, FK, RLS y pruebas de límites de rol sin ampliar ajustes manuales.
- [x] T007-F [US2] Implementar persistencia de checkout y lecturas en crates/persistence/src/sales.rs. Probar dos vendedores por última unidad y cuota, precios congelados, venta en sesión cerrada, rollback, cruces e idempotencia.
- [x] T007-G [US2] Exponer creación, detalle y listado en apps/api/src/sales.rs, DTO y OpenAPI. Probar HTTPS y CSRF, respuestas por rol y stock/cupo concurrentes.

## US3 — Cobro y despacho

- [x] T008-A [US3] Registrar pago manual y fulfillment en transacción por orden, con pruebas de sobrepago concurrente, saldo, transiciones, roles, reintentos y snapshots.
- [x] T008-B [US3] Implementar dashboard de día Lima y CSV privado en Rust. Probar fronteras de fecha, aislamiento y neutralización de fórmulas.
- [ ] T008-C [US1][US2][US3] Integrar transmisiones, venta rápida, cobros, pedidos y resumen en apps/web/src/sales.rs, con estados y navegación accesible de tienda.
- [ ] T008-D [US1][US2][US3] Probar el flujo en navegador móvil/escritorio, builds locales, pruebas nativas/Wasm, PostgreSQL, HTTP, audit y arranque limpio. Registrar el gate y el estado CI.

## Orden

A precede al resto. B y C son independientes tras revisar el diseño. C → D
y E → F → G. T008 requiere T007, y el gate requiere los resultados de todas las
historias antes de abrir 004. En cada avance se verifican los módulos cambiados.
