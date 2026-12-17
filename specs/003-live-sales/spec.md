# 003 — Ventas rápidas
Dependencia: 002 aceptada.
## Aceptación
- OWNER/SELLER inicia o cierra live; pedidos asociados al live o canal MANUAL.
- Seleccionar cliente, variantes/cantidades, total calculado con precios servidor; crear pedido CONFIRMED y reducir stock en transacción.
- Dos vendedores intentan comprar la última unidad: uno gana, otro recibe 409; no stock negativo.
- Idempotency-Key igual y payload igual no duplica pedido ni movimientos; distinto payload 409.
- Mostrar pagos registrados (manuales) y saldo; conservar precios de la venta. Capturar pago positivo dentro del saldo y evitar duplicados por idempotencia.
- Solo venta pagada puede prepararse/entregarse; despachar y entregar deja historial. Dashboard básico por día (ventas confirmadas, cobros separados, pedidos pendientes). Exportar CSV propio con protección contra fórmulas de hoja de cálculo.
