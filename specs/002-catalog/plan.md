# Plan de implementación — 002: catálogo, inventario y clientes

**Rama**: `002-catalog` · **Fecha**: 2026-12-17 · **Spec**: [spec.md](spec.md)

T005 verificada localmente en dominio, PostgreSQL y HTTP. T006 contiene la
interfaz de catálogo y el flujo de clientes. [Evidencia de la API](session-t005-api.md).

Generado con el flujo `speckit.plan` de Spec Kit 1.2.2.dev0 (integración generic),
plantilla inicializada con `setup-plan.sh --json`. No se reinstala Spec Kit.

## Resumen y alcance

T005 incorpora productos/variantes, inventario y movimientos inmutables con
transacciones Rust; T006 incorpora clientes, búsqueda y UI. Se reutilizan Auth,
CSRF, contexto transaccional, TLS y RLS de 001. No se implementan ventas, reservas,
pagos, suscripciones pagadas ni operador. Las fotos opcionales se posponen según
la spec: primero medir necesidad/almacenamiento, sin contratar Storage.

001 supera su gate funcional local con pruebas ejecutadas de A/B, login y alta.
El propietario indicó continuar el 17-12-2026 aunque Actions está bloqueado por
facturación. [Decisión y evidencia](../001-foundation/gate-review.md).
**CI Linux permanece pendiente**; no equivale a aceptación de piloto/despliegue.
No cambiar constitución, ADR, hosting ni presupuesto. No reintentar Actions ahora.

## Contexto técnico

| Aspecto | Decisión |
|---|---|
| Lenguaje | Rust 1.100.1; toolchain y Cargo.lock existentes |
| UI | Leptos CSR 0.8.23 / Router 0.8.17, Trunk 0.22.2, web-sys Fetch; Rust-Wasm |
| API | workers-rs/worker-build 0.9.0, mismo origen y rutas /v1 |
| Persistencia | tokio-postgres 0.7.19, PostgreSQL/Supabase local; SQL parametrizado y transacciones Rust |
| Contratos | DTO serde en crates/contracts; OpenAPI canónica contracts/openapi.json |
| Identidad | Auth REST verificado antes de SQL; rol privado sin BYPASSRLS; no service_role |
| Pruebas | Rust dominio, PostgreSQL real, HTTP/contrato, componentes Wasm y WebDriver Rust existentes |
| Targets | Nativo para core/harness, wasm32-unknown-unknown para browser y Worker; features separadas |
| Dependencias nuevas | Ninguna prevista; UUID/serde/sha2/driver ya fijados |
| Restricciones | PEN entero i64, UUID, UTC; tamaño de body 4096 bytes; listados 20 por defecto, máximo 50 |
| Escala y medición | Datos sintéticos de dos tiendas; FREE 20 variantes activas; medir búsqueda/UI móvil sin prometer rendimiento de cloud |

## Comprobación de constitución

Antes del diseño y después del diseño: conforme para desarrollo local.

- I/VII: monolito modular existente, código propio Rust y cero dependencias nuevas.
- II: tenant_id, FORCE RLS, FK compuestas, grants mínimos, identidad local a cada
  transacción, pruebas negativas por API/SQL; tablas nuevas fuera de Data API.
- III: balance validado, suma comprobada contra overflow, lock de inventario,
  movimiento/auditoría/idempotencia junto con ajuste; jamás borrar movimientos.
- IV: historias/aceptación → diseño → tareas → pruebas primero. Ejecutar CI al
  desbloquearse; el requisito se conserva pendiente, sin inventar resultados.
- V: solo infraestructura local existente, cero aprovisionamiento y cero deploy.
- VI: español, móvil 390 px/escritorio, teclado/foco, carga/error/vacío/cuota.

Sin excepciones de arquitectura ni ADR nuevo. El gate remoto previo a piloto de
001 sigue pendiente. El gate 002 requiere evidencia real del conjunto completo.

## Estructura

```text
specs/002-catalog/{spec,plan,research,data-model,quickstart,tasks}.md
specs/002-catalog/contracts/README.md
crates/domain/src/{catalog,inventory}.rs
crates/domain/tests/{catalog,inventory}.rs
crates/application/src/catalog.rs
crates/persistence/src/catalog.rs
crates/persistence/tests/catalog.rs
supabase/migrations/202612170001_catalog.sql
crates/contracts/src/catalog.rs
apps/api/src/catalog.rs
apps/web/src/catalog.rs
apps/web/tests/components.rs
contracts/openapi.json
tests/foundation/tests/{catalog,catalog_e2e}.rs
xtask/src/{postgres,clean,auth}.rs
```

La estructura extiende el workspace; no hay otro backend/frontend. Los nombres
nuevos son destinos de tareas, no módulos ya implementados.

## Secuencia de implementación

1. **Esta entrega: diseño y núcleo de T005.** Escribir primero tests de balance,
   ajustes bajo reservas existentes, overflow, SKU y precio; implementar tipos de
   dominio privados/validados sin runtime ni persistencia. No afirmar RLS/HTTP 002.
2. **T005 persistencia**: tests reales antes del adaptador; nueva migración (no
   editar las dos aplicadas), ejecutor/ledger y prueba limpia; cuotas activas,
   escritura OWNER, locks y movimientos/idempotencia/auditoría atómicos.
3. **T005 API**: DTO/contrato, rutas autenticadas y pruebas SQL/HTTP negativas,
   rollback e idempotencia. Sin UI que anuncie endpoints aún inexistentes.
4. **T006 clientes y UI**: CRUD acotado a alta/consulta, alias único por canal,
   reutilización explícita, búsqueda/paginación, desactivación y cuota visible.
5. **Gate 002**: suites por target, DB/HTTP/UI real y arranque limpio. Corregir
   fallos antes de cerrar. No abrir 003 ni desplegar automáticamente.

Detalles transaccionales y contratos en [data-model.md](data-model.md) y
[contracts/README.md](contracts/README.md); tareas trazables en [tasks.md](tasks.md).
El estado real se registra en `session-t005-domain.md` y en las casillas verificadas.

## Complejidad

Sin violaciones que justificar. No se añade cron, RPC procedural, colas, SDK JS,
servicios de imágenes, otro framework ni un acceso SQL desde UI.
