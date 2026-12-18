# Modelo de suscripción y uso — 005

| Fuente | Lectura de T011-A |
| --- | --- |
| `subscriptions` y `plans` | Una fila activa de suscripción por tienda y sus límites vigentes en céntimos enteros. FREE se asigna durante el alta. |
| `variants` | Cantidad de variantes activas de la tienda. |
| `order_usage` | Pedidos y reservas creados en el mes calendario de America/Lima. Un mes sin fila tiene uso cero. |
| `member_capacity` | Miembros activos gestionados por el alta de tienda y la gestión transaccional de membresías. |

Las consultas devuelven uso, límite y cupos restantes para cada recurso. Si el
uso supera el límite, los cupos restantes son cero y se conserva el uso real.
El sujeto verificado y la membresía activa restringen todas las lecturas.
El punto de corte mensual se calcula con el reloj de PostgreSQL, dentro de la
transacción que lee el plan.

T011-B/C añadirá la vigencia comercial de un plan y la reconciliación al vencer.
Ese período comercial es independiente del mes calendario que mide el volumen
de pedidos. T012 registrará activaciones manuales en un historial por tienda,
vinculado al operador y al período aplicado.
