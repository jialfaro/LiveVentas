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
