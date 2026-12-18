# Contratos de 005

- `GET /v1/tenants/{tenantId}/subscription` conserva el DTO de 001.
  `?include=usage` devuelve el mismo plan y añade el inicio del mes de Lima y
  los bloques `variants`, `orders` y `members`, cada uno con `used`, `limit`
  y `remaining`. Requiere una sesión y membresía activa.
  Ambas formas devuelven el plan efectivo al momento de la consulta. Al vencer
  el último período iniciado, el plan efectivo vuelve a FREE y el uso sigue
  reflejando los registros de la tienda.
- T012 incorpora `GET /v1/operator/tenants` para metadatos paginados de
  tiendas y `GET` y `POST /v1/operator/tenants/{tenantId}/subscriptions`
  para el historial y la activación manual de un período. Los cuerpos se
  definen al planificar ese incremento y se verifican con el rol separado.

[OpenAPI principal](../../../contracts/openapi.json).
