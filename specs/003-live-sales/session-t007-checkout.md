# Checkout de T007

La API local permite confirmar y consultar pedidos de venta, manuales o de una
transmisión abierta. La pantalla de venta, cobros manuales, despacho,
resumen diario y exportación corresponden a T008.

## Decisiones e implementación

- El requerimiento de seleccionar cliente se implementa como `customer_id`
  obligatorio. El cliente envía variantes y unidades. El servidor obtiene
  precios y congela SKU, nombre y precio en cada línea.
- `crates/persistence/src/sales.rs` toma los locks en orden, usa el mes
  America/Lima del reloj de transacción y verifica la cuota `plans.max_orders`.
  Confirma juntos el pedido, sus líneas, movimiento por variante, uso, auditoría
  y clave idempotente. Reordenar el mismo carrito da el mismo hash.
- `supabase/migrations/202612170003_checkout.sql` aplica FK compuestas, FORCE
  RLS, grants de columna y relación entre una línea y su movimiento. Un SELLER
  puede descontar por una orden de la misma transacción con línea y saldo
  final coincidentes. Reutilizar el identificador de una orden ya confirmada
  no abre un contexto de escritura. El ajuste manual conserva su permiso OWNER.
- `apps/api/src/sales.rs` y `crates/contracts/src/sales.rs` exponen POST/GET
  orders y GET orders/{id}. El listado incluye uso y límite del mes, incluso
  cuando la página está vacía. El saldo inicia en el total del pedido.
- El workflow manual usa las pruebas de persistencia de ventas y la suite
  HTTPS de checkout mediante el harness local.

Las cuatro migraciones anteriores conservan sus hashes. La nueva queda
registrada con SHA-256
`df9111b171614a06508882506fdb56570185bd340ef8b27d66f6f16a89068ae4`.
Cargo.lock conserva sus dependencias. Desarrollo local Rust Full Stack con
presupuesto cero.

## Verificación

- `cargo xtask migrate-foundation`: aplicó la quinta migración.
- `cargo test --locked --offline -p liveventas-persistence --features native,test-support --test sales --test catalog`:
  seis pruebas de checkout y trece de catálogo aprobadas. Dos SELLER
  compitieron por la última unidad con un solo ganador. El mismo resultado
  se verificó para el último cupo del mes. Los casos de stock reservado,
  reintento y precio congelado, órdenes/sesiones de otra tienda, contexto
  de venta reutilizado y fallo tardío de auditoría pasaron.
- `cargo xtask test-data-api`: veinte tablas privadas fuera de Data API.
- `cargo test --locked --offline -p liveventas-foundation-tests --test openapi`:
  contrato de 22 rutas y 26 operaciones.
- `cargo xtask verify-clean-foundation`: exit 0 en `liveventas-clean-29e244e9`.
  Pasaron 26 pruebas PostgreSQL y dos escenarios HTTPS de checkout, con
  concurrencia por la última unidad y rechazo del pedido 31 sin consumir stock.
  También pasaron los builds Trunk/Worker y la regresión Auth, catálogo,
  transmisiones y navegador 001/002.
- Pruebas nativas de API, dominio y xtask. Clippy del adaptador nativo,
  Worker Wasm con y sin configuración local, pruebas HTTP, OpenAPI y xtask.
  Formato y guardas del repositorio aprobados.

La primera prueba de cuota quedó esperando cuando su fixture síncrona
intentó actualizar una fila antes de que el driver Rust procesara el rollback.
Se canceló solo la consulta de test bloqueada y se corrigió la secuencia de
fixture. El código de checkout mantiene su rollback por transacción.

CI Linux permanece pendiente por la incidencia de facturación registrada
en 001. La validación completa de la vertical continúa en T008.
