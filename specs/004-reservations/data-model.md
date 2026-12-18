# Modelo y transacciones — 004

## Entidades privadas

| Entidad | Cambio previsto |
| --- | --- |
| tenants | `reservation_ttl_minutes` de 001 tiene valor inicial 1440. OWNER vigente puede modificarlo para las reservas siguientes. |
| variants y variant_price_changes | La variante conserva su precio inicial. El historial por variante guarda ambos precios, actor, clave, fecha y referencia a auditoría. Catálogo y checkout usan el último cambio. |
| reservation_settings_requests | Guardar el plazo anterior y el aplicado por tienda, actor y clave, con RLS y FK compuesta. Actualizar la tienda y registrar auditoría en la misma transacción. |
| orders | RESERVATION nace HELD con expires_at fijo. La consulta obtiene `confirmed_at` del asiento de historial de la conversión. Los datos de venta de 003 conservan su fecha de alta. |
| order_items | Conservar FK de tienda, cantidad y datos congelados. Retener y consumir las mismas líneas. |
| stock_movements | Añadir tipo y deltas reservados. Una retención y una sola salida por línea de reserva. La salida puede liberar o consumir. Movimientos de ventas y ajustes previos se conservan. |
| payment_entries | Secuencia inmutable por pedido con recibos y entradas de devolución. Cada asiento conserva método, referencia, monto, actor, fecha, neto y saldo. |
| reservation_status_history | Fecha, actor, estados anterior y nuevo, motivo y neto con FK compuestas. La salida de stock se registra en la misma transacción cuando corresponde. |
| order_usage, solicitud idempotente y auditoría | Reutilizar el contador compartido y el patrón de ledger. El replay devuelve su resultado original con el rol vigente comprobado. |

## Máquina de estados

| Estado y operación | Rol | Resultado | Efecto sobre stock |
| --- | --- | --- | --- |
| Crear con stock suficiente | OWNER/SELLER | HELD | Suma reservado |
| HELD vigente, abonar dentro del saldo | OWNER/SELLER | HELD, incluso si queda saldo cero | Conserva |
| HELD vigente, confirmar pagada | OWNER/SELLER | CONFIRMED | Resta físico y reservado |
| HELD vencida, neto cero | Conciliación | EXPIRED | Resta reservado |
| HELD vencida, neto positivo | Conciliación | REVIEW_REQUIRED | Conserva |
| HELD vigente, cancelar con neto cero | OWNER/SELLER | CANCELLED | Resta reservado |
| HELD con abono, iniciar cancelación | OWNER | REVIEW_REQUIRED | Conserva |
| REVIEW_REQUIRED, abono o devolución manual | OWNER | REVIEW_REQUIRED con nuevo neto | Conserva |
| REVIEW_REQUIRED, confirmar pagada | OWNER | CONFIRMED | Resta físico y reservado |
| REVIEW_REQUIRED, cancelar después de devolver todo | OWNER | CANCELLED | Resta reservado |

Un abono ordinario se rechaza a partir del vencimiento. La reconciliación
persiste la expiración o revisión, y la resolución de OWNER usa una
solicitud explícita. Una reserva que ya se liberó se conserva para consulta.
CONFIRMED, EXPIRED y CANCELLED son estados finales para operaciones de reserva.

## Locks, permisos y regresión

Las operaciones de stock comparten un lock de comercio por tienda. La
conciliación recorre las reservas relevantes en UUID ascendente y toma el
lock de cada reserva y de sus variantes en orden de UUID. El reloj para la
transición se consulta bajo lock de la reserva. PostgreSQL vuelve a verificar
el plazo al escribir un abono ordinario o una transición desde HELD. El alta
toma los locks de sesión, cuota y catálogo antes de bloquear el stock del carrito.
Si hubo conciliación, el alta corre en un savepoint. Un rechazo de negocio
revierte esa alta y conserva la conciliación exitosa. Un fallo que impide
verificar la consistencia revierte la transacción.

La migración de retención exige un movimiento acotado a la variante, actor
y transacción para actualizar inventario. RLS valida tanto los saldos previos
como los resultantes mediante los deltas. El ajuste manual y la venta
inmediata preservan el reservado. La FK de salida exige el movimiento original
de retención de esa línea. La confirmación consume el físico y el reservado
en una salida única por línea. La expiración y la cancelación con neto cero
liberan todas las líneas en la misma transacción. Las policies
de despacho conservan el estado comercial CONFIRMED.

Los asientos forman una cadena por posición. La FK con su predecesor y los
controles de monto verifican que el neto sea el previo más el recibo o menos
la devolución, siempre entre cero y total. Reporte, detalles y despacho
consultan el último acumulado. Los recibos existentes conservan sus fechas,
referencias y saldos. El reporte reconoce una reserva como venta en la fecha de
confirmación y suma los recibos brutos por su propia fecha. Las devoluciones
ajustan el neto del pedido.

El alta de venta y reserva comparte el espacio de idempotencia de POST orders.
La comprobación compara el tipo de operación y el hash del carrito ordenado.
Se conserva el hash de ventas de 003. Omitir el tipo y declarar SALE son la
misma intención en el contrato propuesto. El replay de alta conserva el
resultado original y la consulta de reserva muestra el estado vigente.

La lista de reservas aplica el filtro de estado al instante de selección en
PostgreSQL. Reconcilia los vencimientos de las filas de esa página en orden
de UUID antes de responder. La configuración del plazo comparte el lock de
comercio con el alta. Repetir un cambio devuelve el plazo aplicado por esa
solicitud, mientras que la consulta de configuración devuelve el vigente.

Cambiar un precio usa el mismo lock de comercio que el checkout. OWNER
registra un asiento que referencia su evento de auditoría y el precio de la
revisión anterior. El primer asiento parte del precio inicial. La clave
reutilizada con el mismo importe y variante devuelve el asiento original.
El pedido conserva siempre el precio de la línea que ya se guardó.
