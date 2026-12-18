# Gate de la fase 005 — Suscripciones y lanzamiento

18 de diciembre de 2026 · Rama `005-subscriptions`

**Demo local con datos sintéticos aprobada por la revisión técnica. Piloto
externo pendiente de requisitos y autorización específica. Presupuesto
autorizado para esta fase USD 0.**

La revisión abarca la aplicación Rust y su configuración local. El
[simulacro T013-A](pilot-local.md) contiene las métricas de carga, recuperación
y costos. La [revisión de privacidad](privacy-pilot.md) contiene el inventario
de datos y los borradores de aviso de cuenta y de tienda.

## Evidencia de aceptación

| Área | Resultado |
| --- | --- |
| Planes y cuotas | FREE en el alta. Se verificaron los límites efectivos, la competencia por el último cupo, el corte de mes de Lima y la continuidad de pedidos tras el vencimiento. [T011](quickstart.md). |
| Operación de plataforma | `/admin` en Leptos, rol independiente, TOTP aprobado, revocación, activación manual idempotente y auditoría. Pruebas por HTTPS y en Chrome de escritorio y móvil. [T012](quickstart.md). |
| Copia y recuperación | Se compararon 34 tablas después de restaurar en una base nueva del clúster aislado. Se verificó el aislamiento de ambas tiendas y los permisos del rol administrativo. [T013-A](pilot-local.md). |
| Correo y acceso | Confirmación de cuentas en Mailpit. Alta de SELLER por UUID de una cuenta confirmada y revocación sintética sin pérdida de la sesión Auth. La entrega externa queda pendiente. [T013-A](pilot-local.md). |
| Exportación y carga | El CSV coincidió con las ventas del simulacro y el acceso se perdió al revocar la membresía. En la medición T013-A, 52 mutaciones alcanzaron p95 de 106 ms en HTTPS local. [T013-A](pilot-local.md). |
| Privacidad en la interfaz | Aviso del uso del correo antes del registro, minimización en Clientes, ayuda para la referencia de pagos y aviso de acceso restringido al descargar CSV. Los borradores completos requieren datos del responsable, plazos y destinatarios. [T013-B](privacy-pilot.md). |
| CI Linux | La consulta de GitHub para el [commit base de T013-A](https://github.com/jialfaro/LiveVentas/commit/53b4338bc2bebccb4986ea7a32c47ac5f699b1bc) devolvió una lista vacía de ejecuciones manuales y de estados. Sigue pendiente una pasada Linux del candidato que se vaya a autorizar. [Historial de CI](../001-foundation/ci-linux.md). |

`cargo xtask verify-clean-foundation` pasó en `liveventas-clean-87584709`.
Incluyó 48 pruebas PostgreSQL, HTTPS y los recorridos Chrome. Se verificaron
la descripción accesible del correo en registro, el aviso de Clientes, las
referencias de cobro y devolución, y el aviso asociado a la descarga de CSV.
La repetición del simulacro completó 52 mutaciones con p95 de 103 ms y
restauró y comparó 34 tablas en 508 ms.

Pasaron el build local de producción, el smoke HTTP de Wrangler, las
restricciones PostgreSQL, OpenAPI, Clippy del frontend Wasm y de las pruebas
de navegador, formato y las guardas de repositorio. La comprobación de Data
API confirmó 30 tablas y una vista privadas. `cargo audit` actualizó RustSec
y revisó 299 dependencias. Registró los dos avisos de mantenimiento ya
conocidos, `chrono` y `paste`. [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html).

## Condiciones de salida a un piloto externo

| Condición | Evidencia pendiente |
| --- | --- |
| Privacidad y atención | Identificar los responsables, canales ARCO e incidentes, los bancos de datos y los flujos de transferencia aplicables. Aprobar los avisos completos y probar el procedimiento de conservación y de respuesta. |
| Alojamiento y correo | Aprobar cuenta, plan, región, alcance y origen HTTPS del piloto. Acreditar entrega desde el remitente aprobado a destinatarios de prueba. Mantener confirmación de correo y revisar que el acceso inicial coincida con el alcance del piloto. |
| Aislamiento remoto y costos | Con datos sintéticos, comprobar TLS, caché desactivada en ambos bindings Hyperdrive, roles mínimos, aislamiento al reciclar conexiones y acceso de operador con MFA. Medir CPU, memoria y uso remoto frente a las cuotas del plan aprobado. |
| Recuperación y operación | Acordar custodia cifrada y retención del respaldo. Probar restauración y acceso Auth en otro clúster. Identificar quién recibe alertas y quién puede pausar acceso o revertir el piloto. |
| Aprobación de salida | Registrar la decisión sobre el commit, destino, audiencia, tipo de datos, cuenta y costo autorizados. La aprobación de una prueba remota con datos sintéticos habilita únicamente el alcance registrado. |

### Registro de autorización externa

| Campo | Estado |
| --- | --- |
| Decisión y persona que autoriza | Pendiente |
| Fecha y commit aprobado | Pendiente |
| Dominio, cuenta, región y plan | Pendiente |
| Audiencia, datos permitidos y alcance | Pendiente |
| Presupuesto | USD 0 |
| Contacto operativo y criterio de pausa | Pendiente |

Si el alcance aprobado se pausa, detener el acceso al entorno piloto,
revocar el acceso de las cuentas afectadas, preservar la evidencia y
aplicar el procedimiento de respaldo o reversión aprobado antes de reabrirlo.

## Seguimiento de la demo

T014 repitió en un stack sintético el recorrido completo con una tienda,
desde la activación en `/admin` hasta el cierre de la transmisión y la
exportación. La validación en Chrome confirma la decisión técnica de
mantener el alcance local. Quedan pendientes los comentarios del
propietario o equipo piloto. [Recorrido y resultados](demo-local.md).
