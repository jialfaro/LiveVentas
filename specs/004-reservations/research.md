# Decisiones de diseño — 004

- **Identidad y cuota.** Usar un solo pedido para reserva y su confirmación.
  La cabecera de reserva conserva `kind=RESERVATION` y sus líneas. Crear consume
  un pedido del mes de Lima. Confirmar, expirar y cancelar conservan ese consumo.
  El mismo identificador pasa al flujo de despacho cuando queda confirmado.
- **Precio y fecha.** Reutilizar el carrito ordenado por UUID y congelar precios
  y nombres al crear. El vencimiento se deriva del reloj PostgreSQL y el TTL
  vigente en ese momento. La configuración inicial es 1440 minutos y OWNER
  puede cambiarla para altas nuevas.
- **Vencimiento bajo lock.** Leer el reloj de PostgreSQL después de bloquear
  el pedido y considerar vencida la reserva cuando `expires_at <= clock_timestamp()`.
  Reconciliar al consultar y antes de decidir stock para ventas, reservas y
  ajustes del conjunto afectado. El resultado de una conciliación legítima
  queda confirmado aunque la operación posterior rechace una solicitud tardía.
  El servicio guarda ese efecto antes de devolver el conflicto de negocio.
- **Revisión.** Cualquier neto positivo mantiene el stock al vencer, incluso
  con saldo cero. OWNER decide entre registrar el saldo y confirmar, o
  registrar devoluciones externas y cancelar al llegar a neto cero.
  Una cancelación activa con dinero abre revisión por OWNER. Un cobro ordinario
  vencido no entra al ledger. La API exige una acción explícita de resolución
  para aceptar un abono de OWNER en revisión.
- **Asientos.** Extender la cadena de cobros existente con posición por pedido
  y tipo RECEIPT/REFUND. El acumulado neto puede bajar. Las lecturas deben
  obtenerlo del último asiento por posición y conservar el saldo de cada
  respuesta original. El resumen de 003 conserva cobros brutos por fecha
  de recibo y cuenta la venta al confirmarse.
- **Concurrencia.** Usar un lock transaccional de comercio por tienda para
  coordinar inventario y conciliación durante el MVP, seguido de los locks
  existentes y de UUID en orden estable. Un establecimiento de mayor volumen
  puede revisar granularidad con evidencia de contención. La sincronización
  queda en Rust y PostgreSQL local.
- **Compatibilidad.** Ampliar las rutas de pedidos de la API. El modo sin
  `kind` de 003 sigue siendo venta inmediata en alta y pedidos confirmados
  en lectura. El filtro `kind=RESERVATION` devuelve las reservas, con su saldo y
  vencimiento. Los registros de devolución tienen su propia ruta e historial.
