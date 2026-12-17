# Revisión local de 003

Rama `003-live-sales`. **Gate funcional local aprobado. CI Linux pendiente.**
T007 y T008 cubren transmisiones, checkout, cobros manuales, despacho, resumen
diario y exportación privada.

| Criterio | Evidencia del recorte |
| --- | --- |
| Transmisiones | OWNER y SELLER activos pueden iniciar y cerrar sesiones. El checkout deriva el canal del live abierto. Las ventas manuales conservan su canal propio. |
| Checkout | La UI busca clientes y variantes, conserva el carrito al cambiar de sección y presenta el total definitivo del servidor. PostgreSQL serializa la última unidad y el cupo, conserva el stock reservado y revierte todos los efectos si falla auditoría. |
| Cobros y despacho | Un recibo manual conserva su saldo tras el cobro y se recupera al reintentar. Dos cobros compiten por el saldo. Con saldo cero se permite preparar, despachar o entregar conforme al historial. |
| Resumen y CSV | Ventas y cobros se cuentan por su propio día calendario en Lima. El CSV privado omite datos de contacto, neutraliza fórmulas y pagina con fecha fija. |
| Aislamiento | Membresía activa y RLS forzada, claves foráneas compuestas, roles SQL mínimos y pruebas negativas con sesiones ajenas, revocadas y sin sesión. |
| Interfaz | Chrome en escritorio de 1280 px y emulación móvil de 390 px. Estados de carga, vacío y error, etiquetas, foco al abrir un pedido y navegación dentro de la tienda. |

## Implementación

- `apps/web/src/sales.rs` y `apps/web/src/sales/` integran las cuatro vistas
  en `/tiendas/:tenant_id/ventas`. El carrito y las claves del último intento
  quedan en memoria mientras la vista de tienda está abierta. El servidor
  confirma stock, precio, saldo, etapa y permisos en la escritura.
- `apps/web/src/store.rs` comparte el ámbito de tienda y su navegación con
  Catálogo y Clientes. La UI consume los DTO públicos con Fetch y CSRF de
  la consola. Los instantes se muestran con zona America/Lima.
- La vista de reportes prepara un archivo por página y adjunta un enlace local
  de descarga. El navegador revoca el enlace al preparar otro reporte o
  salir de Ventas.
- `tests/foundation/tests/sales_e2e.rs` verifica el flujo como OWNER en
  escritorio y como SELLER en móvil, con datos sintéticos y HTTPS local.
  `xtask/src/auth.rs` lo incluye en las suites de arranque limpio y del
  workflow manual.
- Serde se declara como dependencia directa de la web para leer y escribir DTO
  tipados. Ya estaba fijada en el workspace. La guarda mantiene los límites
  de acceso a dominio, persistencia y adaptadores de servidor desde la web.

## Verificación

- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-f8c7f9dd`
  y en la verificación final en `liveventas-clean-0b38d14a`.
  Corrió 30 pruebas PostgreSQL, tres escenarios HTTPS de ventas, las pruebas
  de Auth, tiendas, catálogo, transmisiones y abuso, y los flujos Chrome de las
  tres verticales.
- En Chrome, OWNER confirmó una venta en vivo y registró un cobro parcial.
  SELLER quedó fuera de la tienda hasta que se activó su membresía. En móvil
  se rechazó un importe superior al saldo, se registró el cobro restante, se
  avanzó hasta Entregado y se descargó el CSV para comprobar su contenido.
  En escritorio también se confirmó una venta manual después de cerrar el live.
- `cargo xtask build-foundation` y `cargo xtask test-http` pasaron. El smoke
  comprobó 17 rutas y el MIME de los assets, incluida la entrada directa a Ventas.
  OpenAPI se validó con 26 rutas y 32 operaciones.
- `cargo xtask test-data-api` confirmó que las 23 tablas son privadas.
  `cargo xtask test-db-constraints` comprobó FK compuesta, idempotencia y
  restricción de monto. `cargo xtask migrate-foundation` verificó las seis
  migraciones por SHA-256.
- Pasaron las pruebas nativas de API, dominio, aplicación y xtask, los tres
  componentes Wasm en Chrome, Clippy web/Worker Wasm y del adaptador nativo,
  `cargo fmt --all -- --check` y `cargo xtask check-repository`.
- `cargo audit --no-fetch` revisó 299 crates con la base RustSec local y
  terminó con código 0. Mantiene los dos avisos de mantenimiento de
  `chrono` y `paste` registrados en 002.

Una repetición intermedia de `cargo xtask test-auth` en el stack habitual
falló por transporte durante la regresión de tiendas. El arranque limpio
posterior volvió a pasar esa regresión y el flujo completo de ventas. El
harness muestra el código de salida de curl para diagnosticar otra incidencia
sin publicar el cuerpo ni los headers.

## Estado remoto

CI Linux queda pendiente por la incidencia de facturación documentada en
[001](../001-foundation/ci-linux.md). La revisión funcional usa presupuesto
cero, Docker local y Chrome local. [Plan de la fase 003](plan.md).
