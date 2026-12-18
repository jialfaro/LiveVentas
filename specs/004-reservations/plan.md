# Plan de implementación — 004 Reservas con adelanto

Rama `004-reservations` · [Especificación](spec.md) ·
[Gate local de 003](../003-live-sales/gate-review.md)

T009-A a T009-E y T010 verificadas. Leptos opera las reservas desde el carrito
y la lista de tienda. Catálogo registra cambios de precio auditados para
pedidos futuros.
[Evidencia local](quickstart.md) y [revisión del gate](gate-review.md).

## Objetivo

Retener prendas para un cliente hasta un vencimiento fijado por la tienda.
Registrar adelantos y devoluciones efectuadas fuera de LiveVentas. Confirmar
el mismo pedido al completar el saldo, con stock y cuota consistentes.
Vencida sin dinero neto, la reserva libera stock en la operación que revisa su
vencimiento. Una reserva vencida con dinero registrado queda en revisión de OWNER.

## Contexto técnico

| Capa | Tecnología y alcance |
| --- | --- |
| Dominio | Rust 1.100.1, céntimos PEN i64, cantidades enteras, carrito existente de hasta 20 variantes |
| PostgreSQL | Migración aditiva, tokio-postgres con transacciones Rust, TLS, FORCE RLS, FKs compuestas |
| API | Worker Rust, DTO serde, OpenAPI 3.0.3 y sesión BFF con CSRF e idempotencia |
| Interfaz | Leptos CSR/Trunk, rutas privadas de tienda, eventos UTC con presentación America/Lima |
| Pruebas | Rust nativo/Wasm, Supabase local, HTTPS y ChromeDriver en escritorio y móvil |

## Constitución

La fase reutiliza el monolito, el rol SQL mínimo, los locks transaccionales y
la infraestructura local. La identidad viene del servidor y la membresía se
recomprueba en cada escritura. Los importes, el precio congelado, la secuencia
de asientos, el stock y la cuota tienen validaciones de dominio y restricciones
de persistencia. Las devoluciones registran operaciones externas. Presupuesto
cero y ejecución local, con CI Linux pendiente por la incidencia de 001.

## Artefactos y archivos previstos

- [Decisiones](research.md), [modelo](data-model.md), [contrato propuesto](contracts/README.md)
  y [verificación](quickstart.md).
- `crates/domain/src/{inventory,reservations,settlement}.rs` para stock y transiciones.
- `crates/application/src/reservations.rs` y `crates/persistence/src/` para los casos
  de uso, reconciliación y escritura transaccional.
- `supabase/migrations/` amplía pedidos, ledger, inventario, configuración,
  precios y permisos con diez migraciones verificadas por hash.
- `apps/api/src/`, `crates/contracts/src/` y `contracts/openapi.json` contienen
  las rutas verificadas de reservas y los formatos existentes de 003.
- `apps/web/src/sales/` integra el carrito y la gestión de reservas.
  `tests/foundation/tests/sales_e2e.rs` verifica el flujo en navegador.

## Secuencia

1. T009-A/B. Preparar Spec Kit y contrato propuesto. Probar stock, saldo y
   estados puros, incluido vencimiento con adelanto y resolución OWNER.
2. T009-C. Migrar esquema y permisos, activar retención y reconciliación en
   PostgreSQL, probar rollback y competencia con venta directa.
3. T009-D/E. Registrar asientos, resolver vencidas, confirmar o cancelar,
   configurar TTL y conectar API. Probar carreras, aislamiento y replay real.
4. T010. Integrar el uso en Leptos, ejecutar la suite completa y cerrar el gate.

La lógica pura y la propuesta de API pueden verificarse antes de la migración.
Cada operación se publica en el contrato principal al habilitar su ruta.
