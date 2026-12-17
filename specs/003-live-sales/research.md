# Decisiones de diseño — 003

- **Origen de venta.** Manual o asociada a una transmisión abierta. La API
  deriva el canal de la sesión visible. Una sesión puede cerrar concurrentemente
  con checkout y ambas operaciones toman el mismo lock de sesión para decidir
  el orden. Una transmisión cerrada conserva sus pedidos.
- **Carrito.** Entre 1 y 20 variantes distintas. Rechazar repetidas en vez de
  sumarlas silenciosamente. Normalizar el orden por UUID para el hash y los
  locks. Precio, SKU y nombre se obtienen del catálogo y se congelan en líneas.
- **Cuota.** Reusar `plans.max_orders` y suscripción activa, con lock por tienda
  y período y contador por mes calendario America/Lima. El reloj PostgreSQL
  define la frontera, nunca la zona del navegador. La nueva alta consume una
  unidad en la misma transacción. Se usará el mismo contador en 004.
- **Inventario.** El lock de capacidad de catálogo ya serializa el cambio de
  estado de una variante. Checkout puede reutilizarlo para leer variantes
  activas y demorar un cambio de estado hasta el commit. Las filas de inventario
  se actualizan por UUID ascendente. La migración de checkout debe acotar el
  permiso SELLER al contexto de una nueva orden de esa tienda y actor.
  Se descarta ampliar el ajuste manual a SELLER.
- **Idempotencia.** Hash SHA-256 con campos normalizados y de longitud prefijada.
  El resultado de iniciar una transmisión mantiene su respuesta de apertura
  aunque luego cierre. El replay comprueba membresía actual. Cierre con una
  clave distinta sobre una sesión cerrada devuelve 409.
- **Cobros y resumen.** Registrar importes positivos contra el saldo bajo lock
  de la orden. Dashboard agrupa ventas por fecha de alta y cobros por fecha de
  registro con límites de día Lima. El CSV privado escapa columnas como CSV y
  neutraliza prefijos que puedan interpretarse como fórmulas en valores libres.
