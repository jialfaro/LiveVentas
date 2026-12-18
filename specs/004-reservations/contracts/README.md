# Contrato de 004

[OpenAPI de reservas](openapi.json) documenta el recorte de 004. Las mismas
rutas están incorporadas en el [contrato activo](../../../contracts/openapi.json).

- POST orders con `kind=RESERVATION` crea la reserva con precio del servidor,
  estado HELD y fecha UTC. Sin `kind` sigue funcionando como venta inmediata.
- GET orders y GET orders/{id} con `kind=RESERVATION` muestran reservas.
  `status` filtra la lista de reservas y reutiliza la paginación de 003.
  En el modo por defecto se consultan pedidos confirmados.
- POST payments registra un abono manual. La resolución de una reserva en
  revisión por OWNER envía `review_resolution: true`. GET payments conserva
  su estructura de recibos de cobro.
- POST refunds registra una devolución ya efectuada. GET refunds lista sus
  asientos inmutables. Ambas rutas consultan reservas de la tienda. La
  escritura requiere OWNER en revisión y queda limitada por el neto registrado.
- POST confirm requiere saldo cero. POST cancel conserva la razón y cae en
  revisión si OWNER inicia la cancelación con dinero aún registrado.
- GET reservation-settings lee el TTL de tienda. PATCH lo actualiza con
  OWNER y afecta las altas siguientes. La unidad es el minuto y el valor
  inicial es 1440. Reintentar la escritura con la misma clave devuelve el
  resultado original.
- PATCH variants/{variantId}/price registra como OWNER un nuevo precio en
  céntimos PEN y devuelve el precio anterior y el aplicado. El precio entra
  en vigor para los pedidos siguientes. [Ruta en OpenAPI](../../../contracts/openapi.json).

Mismo origen, sesión activa y respuestas privadas no almacenables. Las
escrituras requieren CSRF e Idempotency-Key UUID. El saldo y el vencimiento
se calculan en el servidor y el contrato no acepta precios del cliente.
