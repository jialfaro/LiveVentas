# Verificación local de reservas

Usar CARGO_HOME, RUSTUP_HOME y PATH del [README](../../README.md).
La especificación contiene el flujo de aceptación y la propuesta de OpenAPI
se verifica antes de conectar la API.

```bash
cargo fmt --all -- --check
cargo test --locked --offline -p liveventas-domain --test reservations
cargo test --locked --offline -p liveventas-foundation-tests --test openapi
cargo check --locked --offline -p liveventas-domain --target wasm32-unknown-unknown
```

## Evidencia de T009-A/B

- Los scripts de Spec Kit prepararon el plan, resolvieron la plantilla de
  tareas y verificaron los artefactos de 004 en su rama. OpenAPI pasó las
  pruebas del contrato vigente y del propuesto, con siete rutas y once
  operaciones en el recorte 004. El test compara los formatos de venta y
  cobro que usan los clientes de 003.
- Las siete pruebas de reservas pasaron junto con la regresión de dominio
  y aplicación. Cubren el ejemplo de stock 5 y venta de 4 rechazada, la
  confirmación con saldo cero, el vencimiento, los permisos de OWNER, los
  extremos de stock, el tope de devolución y el TTL.
- La regresión PostgreSQL de 002/003 pasó con 13 pruebas de catálogo y 10
  de ventas mediante `cargo test --locked --offline -p liveventas-persistence --features native,test-support --test sales --test catalog`.
- Pasaron el check de dominio Wasm y del adaptador nativo, Clippy de dominio,
  aplicación, Worker Wasm y contrato, formato y guardas del repositorio.

## Evidencia de T009-C

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-803f1db1`.
  Ejecutó 36 pruebas PostgreSQL, seis de ellas nuevas para reservas, y la
  regresión HTTPS y Chrome de las fases anteriores.
- La retención conserva el físico, congela el precio y el TTL y consume cuota
  una vez. Una venta y una reserva compitieron por la última unidad y por el
  último cupo FREE en pruebas distintas. En cada carrera hubo un ganador.
  Reutilizar la clave de alta conserva el estado de creación y cambiar el
  tipo de pedido con la misma clave devuelve conflicto.
- Una reserva vencida sin abono liberó sus dos líneas exactamente una vez.
  La liberación se comprobó desde el checkout, el catálogo y el ajuste de
  inventario, incluso si un checkout posterior rechazó el stock solicitado.
  Una reserva con un asiento sintético pasó a revisión y conservó la
  retención. También se probaron el rollback por auditoría, la privacidad
  de reservas en la proyección de ventas y el rechazo de escrituras de stock
  sin movimiento válido.
- `cargo xtask migrate-foundation` verificó siete migraciones en el entorno
  habitual. Se conservaron los 34 pedidos, 122 movimientos y 38 líneas que
  existían antes de la actualización. Dos ejecuciones confirmaron el ledger.
  SHA-256 de `202612180001_reservation_holds.sql`:
  `2c2dff157ba4bab4da3c5d76e0ada50145a33184031c6e19f8e0d2df95113f9b`.
- La regresión sobre la base actualizada pasó con 29 pruebas de catálogo
  y ventas. `cargo xtask test-data-api` comprobó que las 24 tablas de negocio
  quedan fuera de la API de datos. Pasaron Clippy nativo, Worker Wasm y
  xtask, las siete pruebas de dominio de reservas, OpenAPI y las guardas.

Las primeras ejecuciones aisladas detectaron dos problemas de RLS. Se
delimitó la validación del saldo anterior a la política de lectura de la
fila por actualizar y se quitó un ciclo entre policies de pedido y línea.
La última ejecución aislada y la regresión tras actualizar pasaron.

## Integración prevista

T009-D incorpora los asientos y las transiciones de resolución. T009-E
habilita la API de reservas. Tras esas entregas, el arranque limpio debe
probar una reserva sobre stock físico 5 que
retiene 2, registra S/ 20 de adelanto y S/ 60 de saldo, y al confirmarse deja
físico 3 y reservado 0. En el mismo conjunto se prueban vencimientos sin abono,
revisión de una reserva pagada, devoluciones externas, competencia entre
sesiones e idempotencia.

T010 añade el recorrido en Chrome local, con datos sintéticos, en móvil y
escritorio. [Contrato propuesto](contracts/README.md).
