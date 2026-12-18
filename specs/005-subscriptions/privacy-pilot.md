# Privacidad y avisos del piloto de LiveVentas

Revisión del 18 de diciembre de 2026. Los avisos de este documento son
borradores para el piloto externo. Completar los campos entre corchetes y
aprobar el texto antes de recoger datos reales. La demo local usa datos
sintéticos.

## Datos y acceso observados

| Flujo | Datos y finalidad | Acceso y copias relevantes |
| --- | --- | --- |
| Registro y autenticación | Correo, credenciales de cuenta y códigos para confirmar identidad y abrir sesión. El operador usa un factor TOTP aprobado. | Supabase Auth valida credenciales y factores. El Worker usa cookies de sesión HttpOnly, Secure y SameSite Strict. Auth tiene sus propias tablas de cuentas, sesiones y factores. |
| Tiendas y membresías | Nombre de la tienda, UUID de usuario, rol y estado para asignar acceso. | OWNER añade por UUID a un SELLER ya registrado, según el cupo. RLS limita las lecturas a la tienda y comprueba la membresía activa. |
| Compradores | Alias y canal, con nombre y contacto opcionales, para identificar al comprador y coordinar el pedido. | OWNER y SELLER activos acceden dentro de la tienda. La idempotencia de alta en `catalog_requests` también conserva una copia del alias, el nombre y el contacto que se guardaron. |
| Ventas y reservas | Pedido, variantes, estado, fechas, importes, métodos, referencias opcionales, devoluciones y actor para llevar saldos y despachos. | El personal autorizado registra operaciones externas manualmente. Los campos de texto pueden contener información personal si la tienda la pega. El historial y las claves de idempotencia tienen trazabilidad propia. |
| Exportación | Alias, ID de pedido, fecha, canal, estado, moneda, total, cobrado y saldo en el CSV de un día. | Las exportaciones se limitan a la tienda y salen con `Cache-Control: no-store`. La descarga crea una copia que se protege fuera de LiveVentas. |
| Administración | UUID de operador, factor aprobado, estado, nombre de tienda, cuotas, plan, períodos y solicitudes auditadas. | La credencial de plataforma tiene acceso limitado a esos metadatos. Las rutas de operador exigen membresía activa y MFA. |
| Seguridad operativa | IP de origen para limitar solicitudes de Auth, UUID de solicitud y actor para diagnóstico y auditoría. | El Worker deriva una clave para el limitador de Auth. La configuración y retención de registros de los proveedores se validan antes del piloto. |
| Respaldo | Copia lógica de PostgreSQL, incluidas tablas operativas y de Auth. | El simulacro hizo la restauración en una base aislada con datos sintéticos. Un respaldo real necesita cifrado, acceso limitado, custodia y retención aprobadas. |

La sesión de acceso usa la vigencia que emite Auth, con un máximo admitido
por el Worker de una hora. Las cookies de renovación y protección CSRF tienen
hasta siete días en el Worker. La verificación de operador tiene 15 minutos
y queda ligada a la sesión, al factor y a la revisión de acceso. Los plazos
de cookies son independientes de la conservación en la base.

## Decisiones para el piloto externo

- **Responsabilidades.** Como base de trabajo, LiveVentas define finalidades
  de cuentas, seguridad y administración de planes. Cada tienda define la
  finalidad del registro de sus compradores y de sus exportaciones. Validar
  esa asignación, la identidad y el domicilio de las partes, el encargo entre
  tienda y plataforma y la base aplicable a cada finalidad. El aviso previo
  debe cubrir finalidad, destinatarios, datos requeridos u opcionales,
  consecuencias, transferencias, conservación y medios para ejercer derechos.
  [Ley 29733, artículos 14 y 18](https://www.sat.gob.pe/transparenciav2/Normas/descargar/LEY%20N%2029733.pdf#page=6).
- **Proveedores y transferencias.** Confirmar cuenta, plan, región de Supabase,
  ubicaciones aplicables a Cloudflare Workers y Hyperdrive, SMTP y custodia
  de respaldos. Revisar los acuerdos de tratamiento, subencargados y flujos
  fuera del Perú. En los bindings de comercio y operador, comprobar la
  configuración de caché desactivada y el aislamiento remoto antes de usar
  datos reales. [Reglamento, arts. 13 y 21](https://www.gob.pe/institucion/anpd/normas-legales/6554453-n-016-2024-jus) · [Flujo transfronterizo ante la ANPD](https://www.gob.pe/9253) · [Residencia de Supabase](https://supabase.com/legal/privacy-resources/data-residency-and-transfers-faq) · [Acuerdo de Supabase](https://supabase.com/legal/customer-resources/data-processing-addendum) · [Acuerdo de Cloudflare](https://www.cloudflare.com/cloudflare-customer-dpa/) · [Caché de Hyperdrive](https://developers.cloudflare.com/hyperdrive/concepts/query-caching/).
- **Conservación y derechos.** Definir los plazos por categoría, incluidos
  historial, registros de idempotencia, exportaciones y rotación de copias.
  Probar un canal de acceso, rectificación, cancelación y oposición. Verificar
  la identidad del solicitante, asignar la petición a la tienda o a la
  plataforma según su finalidad y registrar atención y respuesta. Al atender
  una solicitud, localizar también las copias de idempotencia, exportaciones
  y respaldos. Una restauración debe respetar las bajas o correcciones
  posteriores antes de volver a dar acceso. LiveVentas todavía requiere un
  procedimiento operativo para atender estas peticiones y aplicar su
  conservación. [Derechos ARCO](https://www.gob.pe/9270-que-son-los-derechos-arco).
- **Registro y contacto.** Identificar los bancos de datos de cada parte,
  revisar su inscripción y los flujos transfronterizos, y evaluar si corresponde
  designar Oficial de Datos Personales. Confirmar el contacto que recibirá
  solicitudes y el que atenderá incidentes. [Registro de bancos de datos](https://www.gob.pe/institucion/anpd/pages/8060-inscribir-banco-de-datos-en-el-registro-nacional-de-proteccion-de-datos-personales) · [Directiva sobre el Oficial de Datos Personales](https://www.gob.pe/institucion/anpd/normas-legales/7574631-100-2025-jus-dgtaipd).
- **Incidentes.** Registrar cuándo se tomó conocimiento, los datos y tiendas
  afectados, las consecuencias y las medidas de contención. Restringir
  accesos comprometidos y preservar evidencia con acceso limitado. El
  Reglamento exige que el encargado informe de inmediato al responsable.
  El artículo 34 fija un máximo de 48 horas para avisar a la ANPD en los
  supuestos descritos allí y establece cuándo avisar también a las personas
  afectadas y al Centro Nacional de Seguridad Digital. [Reglamento, arts. 34 a 36](https://www.sat.gob.pe/TransparenciaV3/Portals/0/Docs/NormasOtrasEntidades/DecretoSupremo016-2024-JUS_ReglamentoLey29733_LeyProteccionDatosPersonales.pdf#page=23).

## Borrador para registro de cuenta

> [Nombre o razón social del responsable], con domicilio en [domicilio],
> administra el banco de datos [nombre y datos de identificación del banco].
> Usamos tu correo para confirmar la cuenta y permitirte iniciar sesión.
> El acceso requiere un correo verificado y una contraseña. Usamos el
> identificador de tu cuenta y tu membresía para mostrarte las tiendas a
> las que tienes acceso. Las cookies esenciales mantienen la sesión y
> protegen las operaciones del sitio.
>
> Para prestar el servicio intervienen [proveedores, destinatarios y
> funciones]. Los datos se conservan durante [plazos por categoría y
> respaldo]. Los lugares de tratamiento y las condiciones de transferencia
> son [países, regiones y condiciones aplicables]. Puedes solicitar acceso,
> rectificación, cancelación u oposición por [canal comprobado e instrucciones].

Mostrar el aviso final completo antes de enviar el formulario de registro.
El texto breve de la pantalla explica el uso del correo.

## Borrador para compradores

> [Nombre o razón social de la tienda], con domicilio en [domicilio],
> registra tu alias y el canal de atención en [banco de datos de la tienda]
> para identificar y gestionar tu pedido o reserva. Usamos tu nombre o
> contacto solo cuando hace falta coordinar la operación. Puedes dejar
> esos datos opcionales en blanco. El alias y el canal permiten encontrar
> tu pedido y asociar los pagos y el despacho.
>
> El equipo autorizado de la tienda gestiona estos datos con LiveVentas
> como [función e identificación del encargado]. Los destinatarios,
> lugares de tratamiento y condiciones son [detalle aprobado]. Conservamos
> los datos durante [plazos por finalidad y respaldo]. Puedes ejercer
> tus derechos de acceso, rectificación, cancelación y oposición en
> [canal de la tienda e instrucciones].

La tienda comunica su aviso en el canal de venta antes de recoger los datos.
El texto del formulario de clientes orienta al personal a usar los datos
mínimos para atender el pedido.

## Avisos operativos

| Momento | Texto propuesto |
| --- | --- |
| Antes de aceptar un abono de reserva | «Tu reserva vence el [fecha y hora de Lima]. El importe y las condiciones de cancelación y devolución de esta reserva son [condiciones comunicadas por la tienda]». |
| Al registrar un cobro o devolución | «Este registro refleja una operación que la tienda verificó por su cuenta. Consulta el medio de pago para comprobar el movimiento». |
| Al exportar pedidos | «El CSV incluye alias de compradores. Guárdalo en un lugar de acceso restringido a tu tienda». |
| Al explicar un plan pagado | «La suscripción corresponde a tu tienda. El operador activa el período tras verificar el abono externo. Cuando vence el período, se aplica FREE y puedes seguir gestionando pedidos que ya registraste». |

En las referencias de cobros, abonos y devoluciones el formulario pide usar
solo el identificador de la operación y mantener fuera las claves y los
datos bancarios. La tienda define y comunica sus condiciones de reserva al
comprador antes del abono.
