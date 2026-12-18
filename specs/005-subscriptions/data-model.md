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
sin reescribir el historial ni reiniciar los contadores.

## Operación de plataforma

- `operator_memberships` guarda el rol global y su estado por usuario.
  `operator_membership_events` registra altas y revocaciones aplicadas con
  acceso local controlado, junto con el actor PostgreSQL y la fecha.
  El alta o la rotación registra el UUID del factor TOTP verificado en
  Supabase Auth. Un cambio de factor o estado genera una nueva revisión.
  Las membresías anteriores a T012-B requieren aprobar su factor.
- `operator_subscription_activations` vincula de forma inmutable cada
  activación con su tienda y período, el operador verificado, la solicitud
  y la clave de reintento. El alta del período y su auditoría se confirman
  juntas bajo el bloqueo de comercio.
- `liveventas_operator` consulta las columnas necesarias de metadatos y
  contadores bajo RLS. La credencial comercial conserva sus políticas de
  tienda. Los roles de aplicación carecen de escritura sobre membresías
  de operador y su historial de acceso.
- El Worker verifica el token de la sesión con Auth, el nivel AAL2 y que el
  factor aprobado siga verificado. La cookie HttpOnly de operador contiene
  una firma vinculada al usuario, a la sesión, al factor y a la revisión
  de la membresía. Caduca a los 15 minutos. El acceso de datos vuelve a
  comprobar la revisión bajo el bloqueo compartido de la membresía.
