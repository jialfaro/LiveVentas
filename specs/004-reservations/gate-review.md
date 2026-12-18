# Revisión local de 004

Rama `004-reservations`. **Verificación local ejecutada. Cierre pendiente de la
decisión sobre edición de precio. CI Linux pendiente.**

| Criterio | Evidencia |
| --- | --- |
| Stock y apertura | Con físico 5 se retuvieron 2 unidades. Una venta posterior de 4 se rechazó sin mover stock. La creación consume un cupo y la confirmación conserva el mismo pedido. |
| Abonos y confirmación | Chrome completó una reserva de S/ 80 con abonos de S/ 20 y S/ 60. El recibo indicó su carácter interno. La confirmación dejó físico 3 y reservado 0. PostgreSQL verificó el reintento y la confirmación concurrente sin duplicar movimientos. |
| Vencimiento y revisión | El vencimiento sin abono liberó la retención una vez. Con abono, pasó a revisión y mantuvo el stock hasta la devolución manual y cancelación por OWNER. Una prueba con el pedido bloqueado verificó el rechazo del abono tardío. |
| Roles y aislamiento | En móvil, SELLER consultó el plazo y la reserva en revisión. Solo OWNER tuvo las acciones de resolución. Pasaron las pruebas HTTPS con CSRF, idempotencia y acceso entre tiendas, las pruebas SQL de RLS y el cierre de Data API para las 25 tablas privadas. |
| Plazo y precio congelados | OWNER cambió el plazo en escritorio. Las reservas creadas conservan su vencimiento y precio, incluso cuando una prueba sintética altera ambos valores en origen. |
| Auditoría de reservas | La prueba móvil cotejó los eventos persistidos de alta, abono, confirmación, vencimiento, revisión, devolución y cancelación. La prueba nativa del plazo verificó una sola auditoría ante dos solicitudes con la misma clave. |
| Interfaz | Chrome verificó escritorio de 1280 px y móvil de 390 px. En móvil se comprobó el foco en el detalle, la contención horizontal, los filtros, el rechazo de un abono superior al saldo y las acciones de ambos roles. |
| Edición auditada de precio | Pendiente. La especificación de 004 pide auditar cambios de precio. El contrato de 002 permite fijar el valor al crear una variante, y los permisos de PostgreSQL impiden al rol de la aplicación modificarlo. Está verificado el congelamiento del precio de la reserva. Falta decidir si 004 incluye la edición auditada o si se aplaza. |

## Verificación

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-0effbc2a`.
  Ejecutó 43 pruebas PostgreSQL, cinco casos HTTPS de ventas y reservas y
  tres recorridos Chrome de ventas y reservas. También pasaron las suites de
  Auth, catálogo, tiendas, transmisiones y control de abuso.
- Pasaron las pruebas nativas del dominio, aplicación, API, web y xtask,
  las dos pruebas de OpenAPI y los tres componentes Wasm en Chrome. Pasaron
  formato, Clippy del frontend y Worker Wasm, Clippy de persistencia nativa y
  las guardas del repositorio.
- `cargo xtask build-foundation` compiló los artefactos de Leptos y del Worker.
  `cargo xtask test-http` comprobó 17 solicitudes de enrutamiento y el tipo MIME
  de los archivos generados.
- `cargo xtask test-db-constraints` comprobó la clave foránea compuesta,
  la idempotencia única y el monto no negativo en transacciones revertidas.
  `cargo xtask test-data-api` confirmó que las 25 tablas siguen privadas.
- `cargo audit` actualizó la base pública de RustSec al commit `d1dd20eee`
  del 18-12-2026. Revisó 299 dependencias, terminó con código 0 y mantuvo los
  avisos de mantenimiento de [chrono](https://rustsec.org/advisories/RUSTSEC-2026-0543)
  y [paste](https://rustsec.org/advisories/RUSTSEC-2024-0436).

## Estado remoto

El workflow es manual y la revisión de GitHub no encontró ejecuciones
`workflow_dispatch` para `1c46773`, el último commit de la rama al comenzar
la revisión. Sigue pendiente la verificación Linux por la incidencia de
facturación documentada en [001](../001-foundation/ci-linux.md). El gate usa
Docker, Worker y Chrome locales con presupuesto cero.
