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

## Cobros y despacho previstos

Bajo lock de la venta, sumar cobros de esa orden, asegurar monto dentro del saldo
y guardar asiento, idempotencia y auditoría. PENDING → PREPARING → SHIPPED →
DELIVERED, con entrega directa desde PREPARING. Solo CONFIRMED con saldo cero.
La API informa que el registro es manual. CSV desde una lectura autorizada de
la tienda, con límites de consulta y datos propios.
