# Contrato de 003

Prefijo `/v1/tenants/{tenantId}`. Contratos se incorporan a `contracts/openapi.json`
al habilitar cada operación. Lectura con sesión activa. Escritura con sesión,
CSRF e Idempotency-Key UUID. La respuesta no se almacena en caché.

| Método y subruta | Contrato |
| --- | --- |
| POST /live-sessions | `channel`, `label`. 201 con UUID y fecha UTC de inicio. |
| GET /live-sessions | `open`, `limit`, `cursor` opcionales. 200 paginado. |
| POST /live-sessions/{id}/close | Objeto JSON vacío `{}`. 200 con fecha UTC de cierre. |
| POST /orders | Cliente, sesión opcional y 1–20 líneas `variant_id`, `qty`. Sin sesión, canal MANUAL. 201 CONFIRMED con saldo inicial y precios congelados. |
| GET /orders | Listado de pedidos propios paginado. |
| GET /orders/{id} | Pedido propio, líneas, cobros y estado de entrega. |
| POST /orders/{id}/payments | Método, importe positivo, referencia opcional. Devuelve recibo interno, saldo restante y registro manual. |
| POST /orders/{id}/fulfillment | Etapa siguiente autorizada. Devuelve estado e historial. |
| GET /dashboard | Resumen de día Lima con ventas, cobros y pendientes separados. |
| GET /orders/export | CSV privado, acotado y protegido de interpretación de fórmulas. |

Estados UUID/paginación/body inválidos 400, falta de sesión 401, CSRF/rol 403,
recurso ajeno o invisible 404, cargo de cupo/stock/estado/idempotencia 409,
validación de dominio 422, rate limit 429 y dependencia temporal 503. Clave
idéntica con el mismo contenido devuelve el resultado original.

Inicio, listado y cierre de transmisiones están disponibles en el Worker local.
Las rutas de pedidos, cobros, despacho, resumen y exportación pertenecen a las
siguientes entregas del plan. El listado de transmisiones admite `open=true`
para abiertas y `open=false` para cerradas. Si se omite, devuelve ambos estados.
