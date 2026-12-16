# 004 — Reserva con pago/adelanto
Dependencia: 003. Historia P1: durante live retengo prendas para cliente con fecha límite y registro pago parcial o completo manual.
## Aceptación
- Stock físico 5, reservado 0: reservar 2 -> físico 5, reservado 2, disponible 3; venta de 4 posterior falla sin cambios.
- Reserva S/80: registrar S/20 por Yape -> saldo S/60, estado HELD y recibo interno explícitamente no bancario; registrar S/60 -> saldo 0. Confirmar -> físico 3, reservado 0, CONFIRMED, un único pedido; repetir confirmar no duplica movimientos.
- Reserva sin pago y vencida -> EXPIRED + libera stock exactamente una vez, incluso si compiten dos solicitudes. No requiere cron para que inventario vuelva a estar disponible en la operación.
- Reserva vencida con abono -> REVIEW_REQUIRED; reserva sigue reteniendo stock hasta que OWNER resuelva; mostrar adelanto/saldo/fecha y advertencia. OWNER puede registrar devolución externa efectuada; cancelar/expirar cuando net_paid=0 libera stock.
- Si pago llega al tiempo del vencimiento, serializar con lock y reloj BD: pago sobre EXPIRED no se registra automáticamente; informar gestionar pago externo y crear nueva reserva si hay stock.
- Validar cantidades, monto <= saldo, stock, rol, estado, solicitud idempotente y tenant. Cancelación, devolución y cambio de precio quedan auditados; precio congelado.
- Filtros: activas, vencidas sin pago, revisión, confirmadas; UX rápida para registrar abono y ver saldo. Configurar TTL por tienda, default 24 h; cada reserva mantiene su vencimiento inicial.
