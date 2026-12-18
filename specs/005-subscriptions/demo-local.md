# Demo local de LiveVentas — T014

El recorrido usa **Tienda Costa Demo**, cuentas sintéticas y los servicios
locales de LiveVentas. El alcance se recoge en el [gate 005](gate-review.md).

## Reproducir la demo

Con el [entorno Rust y Supabase local](../001-foundation/quickstart.md) listo,
dejar libres los puertos 54332, 54334, 54341, 8788 y 9515. Ejecutar desde la raíz.

```bash
cargo xtask demo-local
```

El comando prepara un stack aislado, confirma cuentas por Mailpit y abre
Chrome en escritorio y modo móvil. Un operador con TOTP habilita PRO en
`/admin`. OWNER añade SELLER por UUID y el equipo completa una venta y una
reserva en la misma transmisión. El comando detiene el stack de la demo,
conserva sus volúmenes y devuelve la ruta de las capturas y el CSV bajo
`test-results/demo-local/`.

## Sesión interactiva

Con los mismos servicios y puertos disponibles, ejecutar desde una terminal.

```bash
cargo xtask demo-local --review
```

Cuando aparezca «Revisión lista», abrir el archivo `acceso-demo.txt` indicado
en la terminal. Contiene los enlaces locales y las dos cuentas sintéticas
de propietario y vendedor. Chrome verifica ambas sesiones al preparar la
tienda. El archivo es de lectura y escritura para el usuario que ejecutó el
comando.

En **Ventas → Transmisiones**, elegir **Directo de demostración**. La tienda
está en PRO y tiene cinco unidades de `DEMO-M` disponibles. El comprador
`compradora-demo` está registrado en TikTok. Desde ahí se puede realizar
la venta y la reserva del recorrido siguiente. También se puede consultar
**Plan y uso** con la cuenta de propietario.

Pulsar Intro en la terminal para cerrar la sesión. A los 60 minutos se
cierra automáticamente. Al finalizar, se retira el archivo de acceso,
se detienen los servicios de la demo y se conservan sus volúmenes locales.

## Recorrido y resultado esperado

| Paso | Acción | Resultado |
| --- | --- | --- |
| Alta | Crear **Tienda Costa Demo**, abrir **Plan y uso** y consultar como propietario. | La tienda empieza en FREE con 1 de 1 miembros. |
| Operador | Iniciar sesión en `/admin`, verificar TOTP y activar PRO con la confirmación de abono sintético. Volver a la tienda y añadir SELLER por UUID. | El historial muestra el período PRO auditado. La tienda queda en 2 de 3 miembros. |
| Preparación | Crear un polo de talla M y color azul con SKU `DEMO-M`, precio S/ 49.90 y cinco unidades. Registrar el alias `compradora-demo` en TikTok. | El producto y el comprador se encuentran por SKU y alias desde Ventas. |
| Venta en vivo | Abrir la transmisión **Directo de demostración**. SELLER vende dos polos, registra S/ 99.80 y marca el despacho como entregado. | El pedido queda entregado con saldo cero. |
| Reserva | Apartar un polo en la misma transmisión. Registrar S/ 20.00 de abono. | Quedan S/ 29.90 por cobrar, tres unidades físicas y una reservada. |
| Cierre | Cerrar la transmisión. Completar S/ 29.90, confirmar la reserva y marcarla como entregada. | Quedan dos unidades físicas disponibles y cero retenidas. La confirmación reutiliza el pedido de la reserva. |
| Resumen y CSV | Abrir **Resumen** para el día de Lima y descargar el CSV. Revisar **Plan y uso**. | Dos pedidos entregados, S/ 149.70 cobrados y cero pedidos pendientes. El CSV contiene dos filas de datos. La cuota mensual figura en 2 de 1000 pedidos y reservas. |

Para recorrerlo a mano, arrancar el Worker HTTPS local como indica la guía
de [Auth y tiendas](../001-foundation/quickstart.md) y abrir `/registro`
con un correo sintético. Para comprobar la parte administrativa, usar una
cuenta con factor aprobado según la [guía de operador](quickstart.md#probar-la-consola-de-operador).
Con una sola cuenta OWNER también se puede probar venta, reserva, cierre
y CSV en FREE. En ese caso el uso esperado es 2 de 30 pedidos y reservas.

## Feedback y decisión

Registrar los comentarios de quien recorra la demo junto con la pantalla,
el paso y el resultado observado. Para una sesión de evaluación, anotar
cuánto se tarda en confirmar la venta a partir del alias y el SKU,
si se distingue el stock retenido y si resulta claro cómo cerrar una
reserva después de cerrar la transmisión.

La decisión técnica permite usar la demo local con datos sintéticos.
La revisión de la experiencia con el propietario o equipo piloto queda
pendiente. Las condiciones para validar con clientes, correo y alojamiento
externos se mantienen en el [gate 005](gate-review.md#condiciones-de-salida-a-un-piloto-externo).

## Resultado de la ejecución

`cargo xtask demo-local` pasó en `liveventas-clean-033ad05f`. El recorrido
automatizado en Chrome duró 16,36 s. Se verificaron el plan PRO auditado, el
alta de SELLER, el saldo pendiente de S/ 29.90 durante la reserva, la
confirmación después de cerrar el live y la descarga del CSV desde el
navegador. Tras la entrega, el resumen mostró S/ 149.70 en tres cobros y
cero pedidos pendientes. La cuota quedó en dos pedidos.

La vista móvil de 390 px mostró importe, abono y saldo en el detalle de la
reserva. El resumen de escritorio mostró importe, cobros y pendientes
junto a la descarga. Las capturas y el CSV sintético de esta ejecución
quedaron en `test-results/demo-local/3d5ce31cf69c466cabd8fd2d612632c0/`.
El tiempo corresponde a la automatización local. La medición de uso con
una persona y sus comentarios quedan por registrar.

`cargo xtask verify-clean-foundation` también pasó en
`liveventas-clean-4924597c`, con 48 pruebas PostgreSQL, las suites HTTPS y
Chrome, la carga y la restauración de 34 tablas. Pasaron las pruebas de
xtask y OpenAPI, Clippy del comando y del recorrido, formato y las guardas.

Tras añadir `--review`, el recorrido automatizado volvió a pasar en
`liveventas-clean-78c1ace5` con dos pedidos entregados y el CSV de dos filas.
En `liveventas-clean-c5f39edc`, `cargo xtask demo-local --review` verificó
las sesiones de propietario y vendedor en Chrome, y preparó el archivo
ignorado por Git con permisos `0600`. `/login` y `/v1/health` respondieron
HTTP 200 por HTTPS con la CA local. Al pulsar Intro se retiró el archivo,
se restauró la configuración Auth habitual y se cerró el stack sintético.
