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
