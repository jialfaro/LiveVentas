# Tareas — 004 Reservas con adelanto

Generadas con el flujo local de Spec Kit desde la especificación y el gate de
003. Las casillas se marcan tras ejecutar la evidencia correspondiente.

## Preparación y dominio

- [x] T009-A Preparar plan, decisiones, modelo, OpenAPI propuesto y quickstart. Validar que las rutas de 003 conserven sus DTO existentes en el modo por defecto.
- [x] T009-B Probar primero y luego implementar stock de reserva, expiración, abonos, devoluciones y transiciones en dominio Rust. Cubrir dinero exacto, cero y máximos, roles y estados finales.

## US1 — Retención

- [x] T009-C Ampliar la migración aditiva y las transacciones de inventario para HELD, cuota y reconciliación transparente. Probar carrera entre venta y reserva por el último stock, expiración sin pago, aislamiento SQL, rollback y reintentos en PostgreSQL local.

## US2 — Cobro, resolución y TTL

- [x] T009-D Integrar abonos, devolución OWNER, confirmación y cancelación con la cadena de asientos y el reloj bajo lock. Probar expiración frente a abono, devolución concurrente, confirmación única y snapshots.
- [x] T009-E Exponer API y TTL de tienda, actualizar OpenAPI principal y validar HTTPS, roles, CSRF, usos de 003 y Data API. Mantener el alcance del Worker y Docker locales.

## US3 — Operación en tienda

- [x] T010-A Integrar reservas por cliente y variante, filtros, saldo, pago manual, revisión, devolución y configuración de TTL en Leptos.
- [x] T010-B Verificar el cambio de precio auditado, el recorrido en Chrome móvil y escritorio, builds, casos nativos/Wasm, contrato, arranque limpio y auditoría. Registrar gate local y estado CI.

## Orden

T009-A → B → C → D → E → T010. El gate de 004 requiere el conjunto y es
prerrequisito de 005.
