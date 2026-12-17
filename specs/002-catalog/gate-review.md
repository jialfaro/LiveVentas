# Revisión local de 002

Rama 002-catalog. T005 entrega el catálogo e inventario. T006 integra los flujos
de tienda en Leptos y registra clientes por alias y canal con contacto opcional.
La verificación se ejecuta con datos sintéticos en Docker y Chrome locales.
**Gate funcional local aprobado. CI Linux pendiente.**

| Criterio | Evidencia |
| --- | --- |
| Catálogo | Alta de producto con variante y alta de otra talla desde la UI. Precio en céntimos, búsqueda literal paginada, desactivación y reactivación. |
| Cuota | FREE permite 20 variantes activas. La UI muestra uso y límite. La API rechaza superar el cupo y PostgreSQL prueba la carrera por el último slot. |
| Stock | Ajuste con motivo, historial y saldo tras el ajuste. La UI conserva el formulario si hay conflicto. PostgreSQL comprueba piso reservado, concurrencia, rollback y reintento. |
| Clientes | Alias normalizado por tienda y canal. Duplicado devuelve 409. La UI busca la coincidencia exacta y permite seleccionarla conservando su contacto. |
| Aislamiento | Roles OWNER/SELLER, sesiones, contextos SQL reutilizados, membresía revocada, RLS/FK, protección CSRF y tablas privadas fuera de Data API. |
| Interfaz | Chrome de escritorio y móvil de 390 px. Navegación por tienda, etiquetas, foco al abrir movimientos, tabulación y estados de carga, vacío, error y cuota. |
| Contrato | OpenAPI validada con 18 rutas y 20 operaciones. Las respuestas HTTPS se comprueban con DTO serde estrictos. |

## Cambios y decisiones

- `apps/web/src/catalog.rs` y `apps/web/src/catalog/` contienen las pantallas de
  catálogo, ajustes y clientes. `apps/web/src/console.rs` añade navegación desde
  la tienda y reutiliza el cliente Fetch de Auth. La presentación usa estilos
  locales y el formulario de precio convierte a céntimos sin flotantes.
- `crates/domain/src/customers.rs` normaliza alias. `crates/application/src/catalog.rs`,
  `crates/persistence/src/catalog.rs` y `apps/api/src/catalog.rs` reutilizan
  la tabla de clientes, RLS y el ledger ya migrados. El filtro `handle`, exclusivo
  con `q`, permite recuperar el alias exacto del canal tras un duplicado.
  Los dos caminos usan SQL parametrizado y contexto transaccional verificado.
- `contracts/openapi.json` y `crates/contracts/src/catalog.rs` incorporan los
  contratos privados de clientes. `xtask/src/auth.rs` incluye el E2E de catálogo
  y clientes en la misma suite que llama el workflow manual.

El contacto es opcional y la selección exige una acción explícita. OWNER
administra catálogo y stock, y también puede gestionar clientes. SELLER
consulta el catálogo y puede registrar clientes en su tienda. Las fotos
opcionales se aplazan. Los tres archivos de migración conservan sus SHA-256
registrados y Cargo.lock conserva sus dependencias.

## Comandos de verificación

Los comandos usan CARGO_HOME, RUSTUP_HOME y PATH locales del
[quickstart](quickstart.md).

- `cargo test --locked --offline -p liveventas-api -p liveventas-domain -p liveventas-application -p liveventas-contracts -p xtask`.
- `cargo test --locked --offline -p liveventas-foundation-tests --test openapi`.
- `cargo xtask verify-clean-foundation` pasó en `liveventas-clean-14c75784`.
  Ejecutó 16 pruebas de PostgreSQL, tres escenarios HTTPS de catálogo/clientes
  y los flujos de Chrome de 001 y 002, además de Auth real, tenancy y abuso.
- `cargo xtask build-foundation`, `cargo xtask test-http` y `cargo xtask test-data-api`
  pasaron. Se comprobaron 16 rutas del smoke y los assets. Las 14 tablas de
  negocio permanecen fuera de Data API.
- `cargo test --locked --offline -p liveventas-web --features browser --target wasm32-unknown-unknown --test components` con el runner Wasm y ChromeDriver local.
- Clippy nativo, adaptador nativo con test-support, API Worker y web Wasm con
  `-D warnings` aprobados. Formato, guardas del repo y `git diff --check` aprobados.
- `cargo audit --no-fetch` revisó 299 dependencias con la base RustSec local. Exit
  0, con los dos avisos conocidos de mantenimiento en chrono y paste.

## Estado remoto

El estado de CI Linux sigue pendiente por la incidencia de facturación
comunicada y diferida en [001](../001-foundation/ci-linux.md). Esta revisión
registra evidencia de desarrollo local. El piloto y los recursos cloud
requieren su autorización y controles ya definidos en la constitución.
