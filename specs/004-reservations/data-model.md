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

Comercio adquiere el lock de tienda antes de las claves de solicitud. Las
reservas y órdenes involucradas se bloquean en UUID ascendente, seguidas
por los locks de cuota y catálogo cuando correspondan y, finalmente, las
filas de inventario en UUID ascendente. La conciliación se aplica en el
mismo orden. El reloj para una transición se toma bajo lock de la reserva.
Los fallos de BD revierten la operación y sus efectos. La conciliación
exitosa que precede a un rechazo de negocio se confirma sin aplicar la
operación rechazada.

Las escrituras de inventario requieren evidencia acotada a la variante, pedido
y transacción, con saldos previo y resultante y deltas válidos. Revisar la
policy de ajustes OWNER y la de checkout antes de otorgar UPDATE(reserved)
al rol runtime, pues sus grants actuales protegen esa columna. Ajuste manual
y venta inmediata preservan el reservado. Retención, liberación y consumo
exigen la línea y el evento de la misma reserva. Comprobar por SQL directo
que el contexto de una operación antigua o una tienda distinta se rechaza.
Los permisos de transición comercial también se aplican a las policies de
despacho existentes, para que un cambio de fulfillment no habilite cambios
de estado comercial ni de fecha de confirmación.

Los asientos forman una cadena por posición. La FK con su predecesor y los
controles de monto verifican que el neto sea el previo más el recibo o menos
la devolución, siempre entre cero y total. Tras migrar, reporte, detalles y
despacho consultan el último acumulado. Los recibos existentes conservan sus
fechas, referencias y saldos.

El alta de venta y reserva comparte el espacio de idempotencia de POST orders.
El hash incluye el tipo y el carrito ordenado. Omitir el tipo y declarar SALE
son la misma intención. Los cambios de estado conservan un resultado original
para reintentos, separado del estado actual del pedido.
