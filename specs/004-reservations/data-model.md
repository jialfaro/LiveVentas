# Modelo y transacciones — 004

## Entidades privadas

| Entidad | Cambio previsto |
| --- | --- |
| tenants | Reutilizar `reservation_ttl_minutes` de 001, con valor inicial 1440. Escribir con OWNER vigente y auditar el cambio. |
| orders | Ampliar kind y commercial_status. RESERVATION nace HELD con expires_at fijo. CONFIRMED registra el instante de conversión. Los datos de venta de 003 conservan su fecha de alta. |
| order_items | Conservar FK de tienda, cantidad y datos congelados. Retener y consumir las mismas líneas. |
| stock_movements | Añadir tipo y deltas reservados. Una retención y una sola salida por línea de reserva. La salida puede liberar o consumir. Movimientos de ventas y ajustes previos se conservan. |
| payment_entries | Añadir secuencia inmutable por pedido y entradas de devolución. Conservar método, referencia, monto, actor, fecha, neto y saldo de cada asiento. |
| reservation_status_history | Fecha, actor, estado anterior y destino con FK compuestas. Vincular el cambio de estado a su operación de stock cuando corresponda. |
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
transición se consulta bajo lock de la reserva. El alta toma los locks de
sesión, cuota y catálogo antes de bloquear el stock del carrito.
Si hubo conciliación, el alta corre en un savepoint. Un rechazo de negocio
revierte esa alta y conserva la conciliación exitosa. Un fallo que impide
verificar la consistencia revierte la transacción.

La migración de retención exige un movimiento acotado a la variante, actor
y transacción para actualizar inventario. RLS valida tanto los saldos previos
como los resultantes mediante los deltas. El ajuste manual y la venta
inmediata preservan el reservado. La FK de liberación exige el movimiento
original de retención de esa línea. El vencimiento sin abono verifica la
liberación de todas las líneas antes del cambio de estado. Las policies
de despacho conservan el estado comercial CONFIRMED.

Los asientos forman una cadena por posición. La FK con su predecesor y los
controles de monto verifican que el neto sea el previo más el recibo o menos
la devolución, siempre entre cero y total. Tras migrar, reporte, detalles y
despacho consultan el último acumulado. Los recibos existentes conservan sus
fechas, referencias y saldos.

El alta de venta y reserva comparte el espacio de idempotencia de POST orders.
La comprobación compara el tipo de operación y el hash del carrito ordenado.
Se conserva el hash de ventas de 003. Omitir el tipo y declarar SALE son la
misma intención en el contrato propuesto. El replay de alta conserva el
resultado original y la consulta de reserva muestra el estado vigente.
