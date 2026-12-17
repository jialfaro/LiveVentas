# Modelo de datos y transacciones — 002

Persistencia implementada y verificada localmente el 2026-12-17;
API/UI aún pendientes. Migración aplicada y registrada por hash:
`supabase/migrations/202612170001_catalog.sql`. No editar ni borrar
202612160001_foundation.sql ni 202612160002_tenancy_capacity.sql.
Todas las tablas siguientes viven en liveventas_private, fuera de Data API.
UUID y UTC; cantidades/precios BIGINT mapeados a i64 Rust, sin float.

## Entidades y validación

| Entidad | Campos/constraints |
|---|---|
| products | id UUID PK, tenant_id FK, name trim 1–120 caracteres sin controles, created_at timestamptz; UNIQUE(tenant_id,id) |
| variants | id UUID PK, tenant_id, product_id, sku normalizado ASCII 1–64 bytes A–Z/0–9/._-, size/color trim 1–40 caracteres sin controles, price_minor BIGINT >=0, active bool, created_at; UNIQUE(tenant_id,id), UNIQUE(tenant_id,sku), FK(tenant_id,product_id) |
| inventory | PK(tenant_id,variant_id), FK compuesta variants, on_hand/reserved BIGINT NOT NULL DEFAULT 0; CHECK on_hand >=0 AND reserved >=0 AND reserved <= on_hand |
| stock_movements | id UUID PK, tenant_id, variant_id, delta_on_hand BIGINT !=0, delta_reserved BIGINT =0 en 002, resulting_on_hand/reserved, reason trim 1–200 caracteres sin controles, actor_id, request_id UUID, created_at; FK(tenant_id,variant_id) y FK(tenant_id,actor_id) memberships; snapshot de balance válido |
| customers | id UUID PK, tenant_id, channel enum textual TIKTOK/INSTAGRAM/WHATSAPP/MANUAL, handle normalizado trim+lowercase Unicode 1–80 caracteres sin controles, name opcional trim 1–120, contact opcional trim 1–80 (sin controles); UNIQUE(tenant_id,id), UNIQUE(tenant_id,channel,handle) |
| catalog_requests | tenant_id, actor_id, operation, key UUID, request_hash SHA256 64hex, response_code, ids de resultado opcionales y snapshots tipados de nombre/SKU/talla/color/precio/active/balances/motivo/cliente/created_at; PK(tenant_id,actor_id,operation,key), FK actor compuesta y FK compuestas a cada resultado presente |

Catalog_requests acepta operaciones CREATE_PRODUCT, ADD_VARIANT, SET_VARIANT_ACTIVE,
ADJUST_STOCK, CREATE_CUSTOMER. Un CHECK por operación exige únicamente sus campos
de resultado; nada de tokens, roles, datos de otra tienda o JSON arbitrario. Todos
los snapshots son inmutables y suficientes para reproducir la respuesta original.

Tipos de dominio iniciales: `InventoryBalance` con campos privados y constructor
validado, `adjust_on_hand(delta)` que produce nuevo balance o error sin mutar el
original; `Sku`, `ProductName`, `VariantLabel`, `PriceMinor` y `AdjustmentReason`.
Error de balance inválido al cargar DB se trata como fallo interno saneado; un
ajuste imposible/overflow es conflicto 409, delta cero es validación 422.
No se implementan operaciones de retener/liberar reservas en esta vertical.

## Autorización y grants

FORCE RLS en todas las tablas nuevas. Membresía ACTIVE de la identidad verificada
SET LOCAL en cada transacción, no del body. RLS consulta memberships (la policy
001 permite leer la propia fila); no necesita función privilegiada ni bypass.

| Tabla | Miembro activo | Escritura runtime |
|---|---|---|
| products | SELECT en su tienda | INSERT OWNER; sin UPDATE/DELETE |
| variants | SELECT en su tienda | INSERT/UPDATE OWNER; UPDATE limitado a active en 002; sin DELETE |
| inventory | SELECT en su tienda | INSERT/UPDATE OWNER; en 002 UPDATE solo on_hand; sin DELETE |
| stock_movements | SELECT en su tienda | INSERT OWNER con actor igual a identidad; sin UPDATE/DELETE |
| customers | SELECT en su tienda | INSERT OWNER/SELLER; sin UPDATE/DELETE |
| catalog_requests | SELECT solo actor propio activo | INSERT actor propio activo; operaciones de administración solo OWNER; sin UPDATE/DELETE |

Grants de columnas restringen cambios de ids, tenant, sku, precio o reserved.
Inventario inicial 0/0 por alta; rol runtime no actualiza reserved en 002. Las
políticas no sustituyen la orquestación Rust (mutex de cuota, ledger/idempotencia).
No se otorgan grants a anon/authenticated/PUBLIC. Rol runtime sigue sin ser dueño.
Los tests directos verifican RLS/FK/constraints/inmutabilidad y ausencia de contexto;
la API es el único escritor operativo. No simular reglas multi-fila con PL/pgSQL.

## Transacciones Rust

Orden global: identidad → lock de idempotencia → comprobación de membresía/rol →
replay o advisory lock de capacidad (si cuota) → variante → inventario (si aplica) → escritura de
resultado/movimiento/auditoría/registro idempotente → COMMIT. Al requerir varios
inventarios en fases posteriores se bloquean por UUID ascendente. Usar timeouts
existentes de sentencia/lock y mapear errores sin contenido DB.

### Alta/activación

Advisory_xact_lock sobre (tenant,actor,operación,key); hash del payload normalizado.
Reintento igual retorna snapshot y mismo código original; payload distinto 409.
Tomar advisory_xact_lock con namespace catalog-capacity y tenant UUID antes de
leer límite de plan y contar activas. No ampliar grants UPDATE de subscriptions.
Para alta/reactivación comprobar count < max_variants; desactivar no consume cupo
ni puede borrar historial. No-op de active retorna 200 idempotente sin duplicar un
evento de cambio. Alta producto+variante+inventario 0/0+auditoría+registro en la
misma transacción. UNIQUE(tenant,sku) resuelve la carrera también entre claves
idempotentes distintas. Error deja cero producto huérfano/variante/inventario.
Todos los escritores de capacidad deben compartir el mutex; no cambiar plan en 002.

### Ajuste

Revalidar OWNER activo; inventory SELECT FOR UPDATE por tenant y variant.
Antes se toma FOR SHARE sobre la variante para serializar una desactivación
con el ajuste. Cada transacción fija READ COMMITTED explícitamente: el conteo
posterior al advisory lock ve los commits previos aunque cambie el default DB.
Solo variante activa; inactiva retorna 409. Validar motivo/delta !=0 en Rust.
Construir balance desde fila; checked_add de delta, comparar con reserved antes
de UPDATE on_hand. Insertar un movimiento con snapshot de resultado, auditoría y
registro idempotente. Failpoint únicamente test-support entre UPDATE y movimiento
prueba rollback. Reintento no duplica ni usa balance actual como resultado pasado.

### Cliente

Normalizar alias en Rust antes del hash/INSERT. Duplicado por clave tienda/canal/alias
409 sin tocar contacto del existente. UI consulta ese alias y elige registro.
Mismo alias en otra tienda es válido. Solo alta/consulta; no borrado/edición masiva.

## Índices y lectura

Índices con tenant_id primero; variantes por (tenant_id,active,id), SKU único por
(tenant_id,sku); products por (tenant_id,id); customers por (tenant_id,channel,handle)
y (tenant_id,id); movimientos por (tenant_id,variant_id,id). Listas ordenadas por
UUID con cursor exclusivo base64url UUID, límite 20/1–50. Búsqueda q trim <=120
caracteres sin controles; SKU/nombre o alias según recurso, LIKE con parámetros y
escape literal de %, _ y barra. No concatenar entrada en SQL ni cursor SQL libre.
Inventario devuelve disponible derivado (on_hand-reserved), jamás escrito por UI.
