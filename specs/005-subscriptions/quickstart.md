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
