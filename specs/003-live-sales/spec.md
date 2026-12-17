# 003 — Ventas rápidas
Dependencia: 002 aceptada.
## Aceptación
- OWNER/SELLER inicia o cierra live; pedidos asociados al live o canal MANUAL.
- Seleccionar cliente, variantes/cantidades, total calculado con precios servidor; crear pedido CONFIRMED y reducir stock en transacción.
- Dos vendedores intentan comprar la última unidad: uno gana, otro recibe 409; no stock negativo.
- Idempotency-Key igual y payload igual no duplica pedido ni movimientos; distinto payload 409.
- Mostrar pagos registrados (manuales) y saldo; conservar precios de la venta. Capturar pago positivo dentro del saldo y evitar duplicados por idempotencia.
- Solo venta pagada puede prepararse/entregarse; despachar y entregar deja historial. Dashboard básico por día (ventas confirmadas, cobros separados, pedidos pendientes). Exportar CSV propio con protección contra fórmulas de hoja de cálculo.

## Historias y pruebas independientes

- **US1 / P1 Transmisiones.** Un miembro activo inicia una sesión indicando
  canal social y nombre, consulta las abiertas y cierra su sesión de tienda.
  Otra tienda no puede verla ni cerrarla. Un reintento conserva el resultado.
- **US2 / P1 Venta.** OWNER/SELLER confirma un carrito manual o de una sesión
  abierta. El servidor obtiene los precios y aplica la cuota mensual. Stock,
  movimientos, pedido, contador y auditoría se confirman juntos. El último
  disponible tiene un solo comprador en una carrera.
- **US3 / P2 Cobro y entrega.** Un miembro registra cobros manuales dentro del
  saldo y consulta lo pendiente. Solo con saldo cero puede preparar, despachar
  o entregar conforme a la transición. El resumen diario distingue ventas de
  cobros y el CSV incluye solo la tienda autorizada.

El gate de 003 requiere las tres historias locales, pruebas de aislamiento por
SQL y API, concurrencia y rollback, navegador móvil/escritorio y estado de CI
documentado. Las reservas y devoluciones corresponden a una vertical posterior.
