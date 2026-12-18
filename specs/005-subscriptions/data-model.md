# Modelo de suscripción y uso — 005

| Fuente | Lectura de T011-A |
| --- | --- |
| `subscriptions` y `plans` | Una fila activa de suscripción por tienda y sus límites vigentes en céntimos enteros. FREE se asigna durante el alta. |
| `subscription_periods` | Historial privado de períodos de PRO y BUSINESS identificados por tienda y fecha de inicio UTC, con fin exclusivo. La cuenta comercial tiene permiso de lectura por RLS. |
| `effective_subscriptions` | Vista con permisos del invocador. Proyecta el último período que ya comenzó, aplica FREE al vencer y conserva el plan previo de filas que todavía carecen de períodos iniciados. |
| `variants` | Cantidad de variantes activas de la tienda. |
| `order_usage` | Pedidos y reservas creados en el mes calendario de America/Lima. Un mes sin fila tiene uso cero. |
| `member_capacity` | Miembros activos gestionados por el alta de tienda y la gestión transaccional de membresías. |

Las consultas devuelven uso, límite y cupos restantes para cada recurso. Si el
uso supera el límite, los cupos restantes son cero y se conserva el uso real.
El sujeto verificado y la membresía activa restringen todas las lecturas.
El punto de corte mensual se calcula con el reloj de PostgreSQL dentro de la
misma sentencia que lee el plan. La creación de un pedido o reserva y el
consumo de su cupo comparten el instante de la sentencia de alta, una vez
adquirido el bloqueo de comercio de la tienda.

El período comercial es independiente del mes calendario que mide el volumen
de pedidos. El vencimiento se aplica al consultar el plan y al usar una cuota
sin reescribir el historial ni reiniciar los contadores. T012 añadirá el alta
auditada de períodos, vinculada al operador que verifica el abono externo.
