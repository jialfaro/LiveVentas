# Contratos — 002

Las ocho operaciones de catálogo, inventario y clientes están disponibles en desarrollo
local. El contrato canónico está en `contracts/openapi.json`, con DTO Rust en
`crates/contracts/src/catalog.rs`.

## Transporte y seguridad

Mismo origen HTTPS, Auth BFF 001 y cookies HttpOnly. Identidad verificada antes de
SQL; tenant del path no confiere acceso. UUID path/key, DTO deny_unknown_fields,
JSON <=4096 bytes. Escrituras requieren Origin permitido, X-CSRF-Token y
Idempotency-Key UUID. Rate limit existente por usuario validado; no secrets/logs
PII. Respuestas JSON no-store, request id, errores ApiError existentes.
No aceptar actor, rol, reserved, disponible, plan ni tenant_id en body.

| Método/ruta bajo /v1/tenants/{tenant_id} | Body/consulta | Éxito y permiso |
|---|---|---|
| POST /products | name, variant:{sku,size,color,price_minor} | 201 variante con product_id, product_name y stock 0/0; OWNER |
| POST /products/{product_id}/variants | sku,size,color,price_minor | 201 variante activa+stock 0/0; OWNER |
| GET /variants | q?, active? (true por defecto), limit?, cursor? | 200 items, next_cursor, active_variants, max_variants; OWNER/SELLER |
| PATCH /variants/{variant_id} | active:bool | 200 variante, baja/alta de cupo atómica; OWNER |
| POST /variants/{variant_id}/adjustments | delta_on_hand:i64 no cero, reason | 201 movimiento+balance; OWNER |
| GET /variants/{variant_id}/movements | limit?,cursor? | 200 items/next_cursor; OWNER/SELLER |
| POST /customers | channel,handle,name?,contact? | 201 cliente; OWNER/SELLER |
| GET /customers | q? o handle?, channel?, limit?, cursor? | 200 items/next_cursor; OWNER/SELLER |

Precios/cantidades enteros i64; UI usa serde Rust sobre texto JSON, sin parseo
numérico JS/float. Normalización y límites exactos en [modelo](../data-model.md).
Lista de variantes: id, product_id, product_name, sku, size, color, price_minor,
active, on_hand, reserved, available, created_at. Movimientos: id, variant_id,
delta_on_hand, delta_reserved, resulting_on_hand/reserved, reason, actor_id,
created_at. Cliente: id, channel, handle, name?,contact?,created_at. Sin metadatos
Auth ni entidades DB privilegiadas. Evitar PII en listados públicos: todos privados.

Misma clave/payload devuelve código y snapshot originales incluso si otro ajuste
cambió stock después. Claves se acotan a actor/tienda/operación; reintento verifica
membresía/rol vigentes. Clave igual y payload distinto: 409 Conflict. Delta cero,
precio negativo, SKU o motivo inválido: 422 ValidationFailed; formato JSON
inválido, campo desconocido o clave/cursor inválido: 400 InvalidRequest. Overflow de
ajuste o físico por debajo de reservado: 409 Conflict; cuota: 409 CapacityExceeded.
SKU o cliente duplicado: 409 Conflict. La UI busca el alias exacto con
`handle` y `channel` en la tienda activa y ofrece seleccionar el registro existente.
`q` sirve para búsqueda parcial literal y es excluyente con `handle`.

401 sin sesión; 403 SELLER en escritura OWNER; 404 tienda/recurso invisible o
inactivo por membresía (no confundir con variante desactivada, que sigue visible
con filtro); 403 CsrfRejected; 429 RateLimited; 503 Unavailable saneado. No variar
mensaje para confirmar existencia ajena. No rutas DELETE ni cambio de precio en
este incremento; no rutas de fotos, órdenes, reservas, pagos o planes.

## UI local

`/tiendas/:tenant_id/catalogo` y `/tiendas/:tenant_id/clientes`, desde selector
001. Catálogo: buscar SKU/nombre, precio PEN, físico/reservado/disponible y cuota;
OWNER ve alta/variante/ajuste/desactivar-reactivar, SELLER solo consulta. Motivo
obligatorio; no copiar como UI un campo técnico Idempotency-Key: generar UUID en
Rust y conservarlo al reintentar el mismo formulario. Nueva intención usa otra
clave. Clientes: búsqueda alias/canal y selección explícita de coincidencia.

Criterios: etiquetas accesibles, teclado/foco, carga/error/vacío/cuota y mobile
390 px sin scroll horizontal. No mostrar subida de fotos hasta implementarla.
No modificar navegación /admin ni añadir lógica cliente de autorización como
sustituto de la validación API/DB.
