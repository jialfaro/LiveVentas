# Validación local de 005

Usar las herramientas de Rust y los servicios de prueba descritos en el
[README](../../README.md).

## Uso del plan

1. Crear una tienda sintética y abrirla desde **Mis tiendas**. En **Plan y uso**
   se espera FREE, 0 de 20 variantes activas, 0 de 30 pedidos del mes y 1 de 1
   miembros activos.
2. Crear una variante y una reserva o venta. Volver a la tienda y comprobar el
   nuevo uso. La confirmación de una reserva conserva el pedido que ya se contó.
3. Consultar el mismo recurso con una sesión de otra tienda. La API responde
   404. Una consulta con membresía revocada recibe la misma respuesta.
4. Comprobar que una tienda con más uso de lo permitido conserva ese uso y
   muestra cero cupos restantes.

```bash
cargo test --locked -p liveventas-domain --test billing
cargo test --locked -p liveventas-foundation-tests --test openapi
cargo xtask verify-clean-foundation
```

## Evidencia de T011-A

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-7ac2487d`
  con 45 pruebas PostgreSQL, las suites HTTPS y los recorridos Chrome
  existentes. Se comprobó que el contador de pedidos ignora el mes anterior
  y que al superar los límites se reportan el uso real y cero cupos.
- HTTPS verificó la consulta original, el desglose del plan FREE, el acceso
  de SELLER activo y el rechazo de consultas de otra tienda o tras revocar la
  membresía. Confirmar una reserva conservó el consumo registrado al crearla.
  Chrome comprobó las tres cifras en **Plan y uso**.
- Pasaron la prueba nativa de cuotas, las dos pruebas OpenAPI y los tres
  componentes Wasm en Chrome. Pasaron los builds locales de Trunk y
  Worker, Clippy web Wasm, Worker Wasm y persistencia nativa, formato y
  las guardas de repositorio.
- `cargo xtask test-data-api` confirmó que las 26 tablas siguen privadas.
  `cargo audit --no-fetch` revisó 299 dependencias y terminó con los dos
  avisos de mantenimiento registrados en [004](../004-reservations/gate-review.md).

## Validar el vencimiento

El caso PostgreSQL `paid_period_expiration_serializes_quotas_and_preserves_existing_reservations`
crea períodos sintéticos, mantiene bloqueada la tienda hasta que vence PRO
y verifica la vuelta a FREE. Las altas de venta, variante y vendedor quedan
sujetas a las cuotas de FREE. La reserva previa puede abonarse y confirmarse
con el mismo cupo.

```bash
cargo test --locked -p liveventas-persistence --features native,test-support --test sales paid_period_expiration_serializes_quotas_and_preserves_existing_reservations
cargo xtask test-data-api
```

La base local habitual conservó 287 suscripciones, 287 contadores de miembros
y 112 contadores mensuales de pedidos al aplicar
`202612180005_subscription_periods.sql`. Dos ejecuciones de
`cargo xtask migrate-foundation` verificaron las once migraciones. La nueva
SHA-256 es `ede6d21b9d812970c467c2b3c8588594670c8f1f9ab36d7922fa663647ddcad6`.

## Evidencia de T011-B

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-47008b4d`
  con 46 pruebas PostgreSQL, HTTPS y los recorridos Chrome en escritorio y
  móvil. HTTPS comprobó una tienda con PRO vigente y su proyección FREE
  después de vencer el último período iniciado.
- La prueba PostgreSQL cubrió BUSINESS vigente, un período futuro, altas
  concurrentes que esperaban un bloqueo durante el vencimiento de PRO y una
  reserva confirmada después de la vuelta a FREE. También verificó que una
  identidad ajena queda sin acceso y que OWNER carece de permisos SQL para
  registrar períodos.
- `cargo xtask test-data-api` comprobó 27 tablas y una vista privadas.
  Pasaron las restricciones de PostgreSQL, OpenAPI, el test de dominio,
  Clippy de persistencia y Worker Wasm, formato y las guardas.

Una ejecución intermedia recibió respuestas no JSON en la suite de catálogo.
Se añadió el estado HTTP al diagnóstico, omitiendo el cuerpo y la consulta.
El arranque limpio final pasó con esta revisión. La verificación fue local
y CI Linux queda pendiente.

## Evidencia de T011-C

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-98d37aeb`
  con 47 pruebas PostgreSQL, las suites HTTPS y los recorridos Chrome en
  escritorio y móvil. También compiló Trunk y el Worker Wasm local.
- PostgreSQL verificó la competencia entre alta y reactivación por el último
  cupo de variantes, entre venta y reserva por el último pedido y entre
  altas por el último miembro. Las pruebas de pedidos comprobaron el
  rollback de stock y cuota y el consumo único ante reintentos.
- El calendario de PostgreSQL se probó a las `04:59:59.999999Z` y
  `05:00:00Z` del 1 de enero y el 1 de febrero, a ambos lados de la
  medianoche de Lima. La prueba de concurrencia comprobó que la fecha del
  pedido ganador coincide con el mes que registra su consumo.
- Por HTTPS, una tienda que volvió a FREE con 30 de 30 pedidos rechazó el
  pedido 31 y pudo consultar, cobrar, despachar y exportar pedidos previos.
  También pudo abonar, confirmar y cancelar reservas previas. El consumo
  permaneció en 30 y el stock terminó con dos unidades y cero reservas.
- Dos ejecuciones de `cargo xtask migrate-foundation` verificaron las 12
  migraciones. La comparación de contenido antes y después de aplicar
  `202612180006_order_quota_calendar.sql` confirmó la conservación de los
  198 pedidos y 112 contadores mensuales locales. Su SHA-256 es
  `3d199c780c592d59f52801b01dba12cbd9f0d5ee1249b42bdf15d95316c0fb61`.
- Pasaron `cargo xtask test-db-constraints` y `cargo xtask test-data-api`.
  Se confirmó que la función de calendario solo puede ejecutarse desde el
  rol operativo entre los roles probados y que la Data API mantiene
  privadas 27 tablas y una vista. Pasaron el test de dominio de cuotas, las
  dos pruebas OpenAPI, Clippy de persistencia, API Wasm y pruebas HTTPS,
  formato y guardas de repositorio. CI Linux queda pendiente.

## Probar la consola de operador

La suite local registra y verifica un factor TOTP real de Supabase Auth para
cada operador sintético. Prueba MFA por HTTPS y el recorrido completo de
`/admin` con Chrome.

```bash
cargo xtask migrate-foundation
cargo xtask test-auth
```

Para una sesión manual, preparar una cuenta confirmada de `example.test`
y registrar y verificar su autenticador con Auth como parte del alta
controlada del operador. El comando de alta necesita el UUID de la cuenta y
el UUID del factor verificado. Aprobar el factor tras comprobar con el
operador que corresponde a su autenticador. [Alta TOTP de Supabase](https://supabase.com/docs/guides/auth/auth-mfa/totp).

```bash
cargo xtask operator-access grant "$operator_user_uuid" "$operator_factor_uuid"
cargo xtask prepare-auth
cargo xtask build-auth
tooling/wrangler/node_modules/.bin/wrangler dev --local \
  --config .tools/foundation-auth/wrangler.toml \
  --https-cert-path .tools/postgres-tls/server.crt \
  --https-key-path .tools/postgres-tls/server.key
```

Abrir `https://127.0.0.1:8788/admin`, iniciar sesión y verificar el
código del autenticador. Elegir una tienda, revisar sus cuotas e historial y
confirmar el abono antes de activar un plan. Revocar el acceso local con
`cargo xtask operator-access revoke "$operator_user_uuid"`. Cada cambio
registra el estado, el actor PostgreSQL y el instante.

## Evidencia de T012-A

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-ef7283ae`
  con 48 pruebas PostgreSQL, HTTPS local y Chrome en escritorio y móvil.
  La prueba PostgreSQL verificó el aislamiento de la credencial de operador,
  el bloqueo de acceso a datos comerciales, la limpieza de identidad al
  reutilizar una conexión y el rollback del período si falla su auditoría.
- HTTPS verificó acceso denegado a OWNER y SELLER, CSRF, confirmación explícita
  de abono externo y activaciones PRO y BUSINESS. Dos solicitudes simultáneas
  con la misma clave devolvieron el mismo período. Cambiar el plan con la misma
  clave devolvió 409. Se verificaron ambas paginaciones y el rechazo de consultas
  y reintentos después de revocar el acceso.
- `cargo xtask operator-access` produjo dos eventos al conceder y revocar
  acceso a un usuario sintético del stack habitual. Repetir ambos comandos
  conservó los dos eventos y la membresía quedó inactiva.
- Dos ejecuciones de `cargo xtask migrate-foundation` verificaron las 13
  migraciones. La SHA-256 de `202612180007_operator.sql` es
  `b5b153bcfccaa8ab6ac236609608433cf3bff9213b43334d8095d584ebe4dbd9`.
  `cargo xtask test-db-constraints` y `cargo xtask test-data-api` pasaron.
  La Data API mantiene privadas 30 tablas y una vista. También pasaron las
  pruebas OpenAPI y Clippy de persistencia, Worker Wasm, pruebas HTTPS y xtask.
- `cargo xtask build-foundation` y `cargo xtask test-http` pasaron.
  Wrangler local confirmó 503 al listar tiendas o solicitar una activación
  con el Worker compilado para producción. CI Linux queda pendiente.

## Evidencia de T012-B

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-41e43cb0`
  con 48 pruebas PostgreSQL y las suites locales HTTPS y Chrome. La primera
  ejecución detectó una espera de bloqueo durante la prueba de revocación.
  El caso quedó verificado tras liberar la transacción explícitamente al
  rechazar una revisión de acceso.
- HTTPS registró y verificó un TOTP real en Supabase Auth. Comprobó el rechazo
  de un código incorrecto, CSRF y acceso a datos sin la cookie vigente, incluso
  con una sesión AAL2. Una revocación seguida de una nueva concesión invalidó
  la verificación anterior. El test unitario de la firma comprobó vencimiento
  y vinculación a la sesión y a la revisión de la membresía.
- Chrome probó inicio de sesión, MFA, listado, activación auditada de PRO,
  historial en escritorio y móvil y cierre de sesión desde `/admin`.
- `cargo xtask migrate-foundation` verificó 14 migraciones. La SHA-256 de
  `202612180008_operator_mfa.sql` es
  `481255954f10081588aca77b19f60294847cb9c45bc7b7d789759fdaac10a7c9`.
  Pasaron `cargo xtask test-data-api`, `cargo xtask test-db-constraints`,
  las pruebas OpenAPI y Clippy de los módulos modificados.
- `cargo xtask build-foundation` y `cargo xtask test-http` verificaron
  `/admin` y el rechazo de solicitudes de operador con la configuración
  base del Worker en local. La configuración remota y CI Linux quedan pendientes.
- Se reinició el stack habitual conservando sus volúmenes. Al comparar su
  contenido antes y después, coincidieron los 198 pedidos y el período
  de suscripción. Auth quedó con alta y verificación TOTP habilitadas.

## Simulacro y respaldo de T013-A

`cargo xtask verify-clean-foundation` ejecuta el simulacro completo en un
stack sintético aislado. El [informe del simulacro](pilot-local.md) incluye
la carga HTTPS, la confirmación por Mailpit, el acceso al CSV, la restauración,
las mediciones del build y los umbrales de costos.

## Revisión de T013-B

La [revisión de privacidad y avisos](privacy-pilot.md) explica el tratamiento
de datos y contiene los borradores para cuenta y compradores. El
[gate 005](gate-review.md) registra el resultado de la demo sintética local y
las condiciones pendientes para un piloto externo.

## Demo completa de T014

`cargo xtask demo-local` ejecuta el recorrido de una tienda en Chrome con
cuentas sintéticas. La [guía de la demo](demo-local.md) detalla los pasos,
el resultado y los archivos que genera.
