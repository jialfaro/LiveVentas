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

## Evidencia de T009-D

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-fee20076`.
  Pasaron 42 pruebas PostgreSQL, la regresión HTTPS y los recorridos Chrome
  de las fases anteriores, incluida la venta en escritorio y móvil.
- Las 42 pruebas PostgreSQL incluyen seis casos nuevos.
  Se probó una reserva de 2 unidades sobre stock físico 5 con abonos de S/ 20
  y S/ 60. Al confirmar quedó físico 3 y reservado 0 en el mismo pedido.
  También se comprobaron dos confirmaciones concurrentes, el abono que espera
  un lock hasta después del vencimiento, dos devoluciones que compiten por el
  mismo saldo, el replay de cancelación, el rollback de auditoría y los
  rechazos de RLS para SELLER y reservas con saldo pendiente.
- `cargo xtask migrate-foundation` verificó ocho migraciones. En la base
  habitual se compararon todos los campos de 19 recibos existentes antes y
  después de añadir las posiciones. Pasaron 35 pruebas de catálogo y ventas
  sobre esa base. Una segunda ejecución verificó los hashes y
  `cargo xtask test-data-api` confirmó que las 24 tablas siguen privadas.
  SHA-256 de `202612180002_reservation_settlement.sql`:
  `9e2f90550afba9560ace50f201aae0e7033d0bb135a5e942ed665ff164a64621`.
- Pasaron formato, nueve pruebas de dominio de reservas y cobros, las dos
  pruebas de OpenAPI del contrato vigente y propuesto, Clippy nativo, Worker
  Wasm y xtask, y las guardas del repositorio.

Actualizar la migración junto con el binario de la API. Las escrituras de
recibos deben incluir su posición en la cadena desde esta versión.

## Evidencia de T009-E

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-525d8b5b`
  con 43 pruebas de PostgreSQL y los recorridos HTTPS y Chrome existentes.
  Los dos casos HTTPS nuevos completaron el pedido de S/ 80 y la conciliación
  por vencimiento, incluidos permisos, CSRF, filtros, paginación, abonos,
  devoluciones, cancelación y reintentos. La venta sin `kind` devolvió el
  mismo resultado que el reintento con `kind=SALE` y la misma clave.
- La prueba PostgreSQL del plazo verificó una sola escritura y auditoría ante
  dos solicitudes concurrentes con la misma clave. La prueba HTTPS confirmó
  que OWNER puede cambiar el plazo, que SELLER puede leerlo y que solo las
  reservas nuevas adoptan el plazo vigente.
- `cargo xtask migrate-foundation` verificó las nueve migraciones y conservó
  los plazos de 220 tiendas de la base local de desarrollo. Pasaron 23 pruebas
  de ventas y reservas sobre la base actualizada. `cargo xtask test-data-api`
  confirmó que las 25 tablas siguen privadas. El SHA-256 de
  `202612180003_reservation_settings.sql` es
  `05ee656e7867e39f8871ab8c68d0a61e1542dcf81edd9e1bb6c737009f4ffa83`.
- Pasaron formato, Clippy del Worker Wasm, persistencia nativa, pruebas HTTPS
  y xtask, las guardas del repositorio y las dos pruebas de OpenAPI. El
  contrato activo contiene 30 rutas y 38 operaciones.

## Usar reservas en Leptos

1. En una tienda, abre **Ventas → Nueva venta o reserva**. Selecciona un
   cliente, agrega variantes al carrito y elige **Crear reserva**.
2. Abre **Ver reserva y registrar abono**. Consulta el neto, el saldo y el
   vencimiento en hora de Lima. Con saldo cero puedes confirmar la reserva
   y abrir el mismo pedido para despacho.
3. En **Reservas**, filtra por estado o abre **Plazo de reserva de la tienda**.
   OWNER puede guardar un plazo que se aplica a las altas siguientes.
4. En revisión, OWNER puede completar el abono o registrar una devolución
   efectuada por fuera de LiveVentas. La cancelación para liberar prendas
   requiere neto cero y confirmación del motivo.

[Contrato de reservas](contracts/README.md).

## Evidencia de T010-A

- El caso `owner_manages_reservations_from_the_sales_workspace` de
  `cargo xtask test-auth` pasó en Chrome de escritorio con el Worker HTTPS y
  Supabase locales. Se comprobaron el cambio de plazo, el foco al abrir el
  detalle, los abonos de S/ 20 y S/ 60, la confirmación y el paso al despacho.
  Una segunda reserva pasó a revisión, registró una devolución externa y se
  canceló. El filtro mostró el estado seleccionado y el inventario terminó
  con físico 3 y reservado 0.
- Pasaron los tres componentes Wasm en Chrome, la prueba nativa de acciones
  por estado y rol, los builds de Trunk y del Worker, formato y Clippy del
  frontend Wasm. Se conservaron el contrato y las rutas existentes.
- La primera ejecución de la suite HTTPS falló al comprobar el mensaje de
  abono tardío. El caso pasó de forma aislada y al repetir la suite. La
  aserción ahora informa el estado HTTP y el código al fallar.

## Cierre de T010-B

OWNER puede abrir **Catálogo → Cambiar precio** en la variante. El nuevo
valor aplica a los pedidos siguientes y queda ligado a un evento de auditoría
con ambos importes. La prueba de congelamiento compara una reserva previa y
otra posterior usando los cambios reales de precio y plazo.

Aplicar la migración y usar el Worker de la misma versión para que catálogo
y checkout consulten los nuevos cambios de precio.
[Evidencia y estado del gate de 004](gate-review.md).
