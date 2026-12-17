# Plan de implementación — 003 Ventas rápidas

Rama `003-live-sales` · 2026-12-17 · [Especificación](spec.md)

T007 verificada localmente con API de transmisiones y checkout de venta
confirmada. T008-A/B incorpora cobros, despacho, resumen diario y CSV a la API.
T008-C/D cubre la interfaz y el gate.
[Transmisiones](session-t007-live.md) · [Checkout](session-t007-checkout.md) ·
[Cobros y reportes](session-t008-operations.md).

## Resumen

OWNER y SELLER pueden iniciar o cerrar una transmisión y registrar una venta
confirmada desde su tienda. PostgreSQL conserva las líneas con su precio al vender,
el movimiento de stock, la cuota del mes y la clave idempotente en la misma
transacción. La API registra cobros manuales, gestiona despacho y entrega,
y ofrece resumen diario y exportación CSV privada.

Dependencia funcional local aprobada en [002](../002-catalog/gate-review.md).
La validación Linux queda registrada como pendiente por la incidencia de
facturación. El desarrollo utiliza el Supabase local y el Worker/Rust existentes.

## Contexto técnico

| Capa | Base |
| --- | --- |
| Dominio y uso | Rust 1.100.1, UUID y valores validados de inventario/catálogo |
| Persistencia | tokio-postgres 0.7.19, migraciones aditivas, TLS, roles y RLS de 002 |
| API | Worker Rust, Auth BFF, CSRF, rate limit, OpenAPI 3.0.3 y DTO serde |
| Interfaz | Leptos CSR y Trunk, mismos orígenes/rutas que catálogo |
| Pruebas | Rust nativo y Wasm, PostgreSQL real, HTTPS local y WebDriver Chrome |
| Almacenamiento | PostgreSQL privado. Horas UTC, día/mes comercial America/Lima |
| Dinero | PEN en céntimos i64. Precios del servidor y aritmética comprobada |
| Alcance | 20 líneas por carrito, cantidades enteras positivas, páginas de hasta 50 en JSON y 1000 en CSV |

## Constitución

Componentes dentro del monolito modular Rust. Cada consulta usa tenant_id y
membresía verificada, claves foráneas compuestas y RLS forzada. Checkout ordena
locks, comprueba el stock disponible y confirma todos los efectos juntos.
Pagos manuales y estados se registran como historial inmutable. Uso de recursos
locales existentes con presupuesto cero y pruebas reproducibles.
La siguiente fase de reservas conserva su propio alcance.

## Estructura

- `crates/domain/src/sales.rs` y `crates/domain/tests/sales.rs` para las reglas puras.
- `crates/application/src/live.rs` y `crates/persistence/src/live.rs` para transmisiones.
- `crates/application/src/{sales,settlement,reports}.rs` y `crates/persistence/src/sales.rs` con sus módulos de cobros, despacho y reportes.
- Migraciones aditivas bajo `supabase/migrations/`, registradas por el ejecutor Rust.
- `apps/api/src/live.rs`, `apps/api/src/sales.rs`, `crates/contracts/src/` y `contracts/openapi.json`.
- `apps/web/src/sales.rs` y suites Rust bajo `tests/foundation/tests/` y `crates/persistence/tests/`.

## Entregas

1. **T007 transmisiones y núcleo.** Preparar los artefactos SDD. Probar el
   carrito y el stock en dominio. Entregar inicio, listado y cierre idempotente
   de transmisiones en PostgreSQL y por HTTPS con verificación de roles.
2. **T007 checkout.** Diseñar y probar la migración de pedidos, sus líneas
   y movimientos. Aplicar la cuota de 30 pedidos FREE por mes calendario Lima
   desde el primer alta. Exponer creación y consulta con pruebas de dos
   vendedores por la última unidad, rollback e idempotencia.
3. **T008 cobros y operación.** Registrar cobros manuales dentro del saldo,
   historial de despacho y entrega, resumen diario y CSV de la tienda. Integrar
   la vista Leptos y ejecutar las tres historias en navegador y por HTTPS.
4. **Gate local.** Revisar resultados y evidencia incluyendo aislamiento,
   concurrencia, herramientas, accesibilidad y estado del CI remoto.

Modelo y transacciones en [data-model.md](data-model.md). Decisiones y alternativas
en [research.md](research.md). Interfaces en [contracts/README.md](contracts/README.md)
y verificación en [quickstart.md](quickstart.md).

## Revisión del diseño

Se reutiliza el stack fijado, el contexto transaccional del servidor y las
políticas de datos privados existentes. Los permisos para vender stock se
diseñan en la migración de checkout, con pruebas separadas de cada escritor.
Iniciar/cerrar transmisiones no modifica permisos de inventario, cuentas ni
suscripciones. Fotos, gestión de reservas, devoluciones y cobro automático se
mantienen en su alcance correspondiente.
