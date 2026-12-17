# Contrato de 003

Prefijo `/v1/tenants/{tenantId}`. Contratos se incorporan a `contracts/openapi.json`
al habilitar cada operación. Lectura con sesión activa. Escritura con sesión,
CSRF e Idempotency-Key UUID. La respuesta no se almacena en caché.

| Método y subruta | Contrato |
| --- | --- |
| POST /live-sessions | `channel`, `label`. 201 con UUID y fecha UTC de inicio. |
| GET /live-sessions | `open`, `limit`, `cursor` opcionales. 200 paginado. |
| POST /live-sessions/{id}/close | Objeto JSON vacío `{}`. 200 con fecha UTC de cierre. |
| POST /orders | `customer_id`, `live_session_id` opcional y 1–20 `items` con `variant_id` y `qty`. Sin sesión, canal MANUAL. 201 con `order` CONFIRMED y líneas `items` a precio congelado. |
| GET /orders | Resúmenes de la tienda en `items`, con `limit` y `cursor` UUID opaco. Devuelve `quota` con primer día del mes Lima, uso y límite. |
| GET /orders/{id} | `order` con saldo y estado de entrega e `items` con precios congelados. Los movimientos de cobro se integran en T008. |
| POST /orders/{id}/payments | Método, importe positivo, referencia opcional. Devuelve recibo interno, saldo restante y registro manual. |
| POST /orders/{id}/fulfillment | Etapa siguiente autorizada. Devuelve estado e historial. |
| GET /dashboard | Resumen de día Lima con ventas, cobros y pendientes separados. |
| GET /orders/export | CSV privado, acotado y protegido de interpretación de fórmulas. |

Estados UUID/paginación/body inválidos 400, falta de sesión 401, CSRF/rol 403,
recurso ajeno o invisible 404, cargo de cupo/stock/estado/idempotencia 409,
validación de dominio 422, rate limit 429 y dependencia temporal 503. Clave
idéntica con el mismo contenido devuelve el resultado original.

Transmisiones y pedidos confirmados están disponibles en el Worker local.
Cobros, despacho, resumen y exportación corresponden a T008. El listado de
transmisiones admite `open=true`
para abiertas y `open=false` para cerradas. Si se omite, devuelve ambos estados.
