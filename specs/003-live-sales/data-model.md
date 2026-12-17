# Modelo de datos — 003

Tablas de negocio en `liveventas_private`. UUID y timestamptz, sin cascadas de
borrado. Toda referencia entre entidades de la tienda incluye tenant_id.

| Entidad | Propósito |
| --- | --- |
| live_sessions | id, tenant_id, canal TIKTOK/INSTAGRAM/WHATSAPP, nombre 1–120, started_at/by, closed_at/by nullable en pareja |
| live_requests | tenant/actor/operación/key, hash SHA256 y FK a sesión. Respuesta de inicio siempre abierta. Cierre conserva fecha y actor. |
| orders | id, tenant, cliente, sesión opcional, canal, actor, CONFIRMED, total congelado, moneda PEN, fulfillment inicial PENDING |
| order_items | tenant/order/variant, cantidad positiva, precio no negativo, SKU y nombre congelados |
| order_usage | tenant y mes Lima, conteo compartido para ventas/reservas |
| stock_movements | Vínculo a orden mediante FK compuesta para movimientos de venta. Los ajustes de catálogo conservan su semántica. |
| sale_requests | Scope de tienda, actor, operación y clave. Hash y referencia/snapshot de la respuesta confirmada. |
| payment_entries | Entradas manuales positivas e inmutables con método, fecha, actor y referencia opcional |
| order_status_history | Transiciones inmutables con actor y fecha |

## Transmisiones

Migración nueva `202612170002_live_sessions.sql`. OWNER/SELLER activos leen,
inician y cierran en su tienda. Solo la transición abierta → cerrada puede usar
UPDATE y las únicas columnas editables son closed_at/by. La policy exige que
el cierre pertenezca a la identidad ya verificada. Las solicitudes se insertan
y solo se consultan por su autor activo. FK compuestas para actor/sesión.
Cada escritura Rust toma lock idempotente, valida miembro y confirma sesión,
replay y auditoría juntos. El cierre toma lock de fila y fija la fecha en DB.

## Checkout

Orden de locks: clave idempotente → sesión (si existe) → contador mensual de
tienda → lock de capacidad de catálogo → filas de inventario por UUID ascendente.
El carrito ordenado y validado puede reusarse para adquirir locks y calcular
hash. El cliente es obligatorio. El servidor toma precio, SKU y nombre bajo el
lock de capacidad de catálogo. Primero inserta la cabecera sin confirmar la
transacción para habilitar el contexto local de venta y luego bloquea los saldos.
El mes de cuota y created_at se calculan desde el mismo reloj de transacción.
Un fallo revierte cabecera, líneas, inventario, movimientos, contador y auditoría.

`202612170003_checkout.sql` añade las tablas de pedidos y referencia cada
movimiento de venta a una línea de la misma tienda. El contexto del servidor
referencia una orden recién creada por ese actor en la misma transacción. Para
actualizar stock, RLS exige también la línea y su balance final. El adapter
verifica exactamente una actualización por línea y conserva el reservado.
Los ajustes manuales mantienen la policy de OWNER y los movimientos de venta
son únicos por línea. El idempotency ledger enlaza la orden y devuelve la
respuesta de creación, incluso si un flujo posterior modifica despacho o cobros.

## Cobros y despacho

OWNER y SELLER activos pueden registrar cobros manuales en PEN y cambiar la
etapa de una venta de su tienda. Los asientos admiten YAPE, PLIN,
TRANSFERENCIA y EFECTIVO, con referencia opcional de hasta 120 caracteres.
La API identifica el registro como manual.

`202612170004_order_operations.sql` añade asientos y transiciones inmutables,
y un ledger idempotente que apunta al resultado de cada operación. Orden de
locks: clave idempotente → fila de la orden. El adaptador lee el último
acumulado en una consulta posterior a tomar el lock. La FK al recibo anterior,
la unicidad del acumulado previo y el límite de saldo forman una cadena de
asientos positivos sin bifurcaciones. Registra el importe y los saldos
resultantes en un recibo inmutable. Repetir una clave devuelve ese recibo y sus
saldos originales. GET de pedido muestra el saldo vigente.

PENDING → PREPARING → SHIPPED → DELIVERED, con entrega directa desde PREPARING.
Las etapas solo cambian con saldo cero. La escritura requiere contexto local
de la orden, membresía vigente e historial de la misma transacción. Las
entradas de pago, historial y replay mantienen tenant_id, FORCE RLS, claves
foráneas compuestas y permisos de solo inserción/lectura.

## Resumen y exportación

En una lectura de miembro activo y snapshot PostgreSQL, el resumen separa
ventas por fecha de creación y cobros por fecha de asiento. Los pendientes
cuentan las ventas de ese día que aún estén en PENDING, PREPARING o SHIPPED.
El intervalo es desde la medianoche Lima inclusive hasta la medianoche
siguiente exclusiva. Si no hay día explícito, se usa la fecha Lima del servidor.
El CSV exporta pedidos de ese día con alias de la tienda, moneda, total, cobrado
y saldo. Paginación por UUID con tope de 1000 filas y header de continuación.
Los valores de texto se escapan como CSV y los prefijos de fórmula se neutralizan.
Reservas y devoluciones tienen su propia vertical.
