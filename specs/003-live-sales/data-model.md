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

## Checkout previsto

Orden de locks: clave idempotente → sesión (si existe) → contador mensual de
tienda → lock de capacidad de catálogo → filas de inventario por UUID ascendente.
El carrito ordenado y validado puede reusarse para adquirir locks y calcular
hash. Construir el pedido completo antes de persistir sus efectos. El SQL
parametrizado de inventario debe confirmar exactamente una fila por línea y
proteger `0 <= reserved <= on_hand`. La nueva policy de venta tendrá contexto
local del pedido/actor verificado en el servidor, restringido a las líneas de
ese pedido y a la transacción de alta. El acceso directo sin contexto de venta,
el contexto reutilizado y los cruces de tienda tendrán pruebas negativas. Los
locks y autorización de 002 para ajustes manuales permanecen separados.

## Cobros y despacho previstos

Bajo lock de la venta, sumar cobros de esa orden, asegurar monto dentro del saldo
y guardar asiento, idempotencia y auditoría. PENDING → PREPARING → SHIPPED →
DELIVERED, con entrega directa desde PREPARING. Solo CONFIRMED con saldo cero.
La API informa que el registro es manual. CSV desde una lectura autorizada de
la tienda, con límites de consulta y datos propios.
