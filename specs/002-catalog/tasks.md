# Tareas — 002-catalog

Spec Kit 1.2.2.dev0: `setup-plan.sh --json` y `setup-tasks.sh --json`, plantilla
oficial organizada por historias. Fuente: [spec](spec.md), [plan](plan.md),
[modelo](data-model.md), [contratos](contracts/README.md). Sin extensions.yml/hooks.

Se conservan T005/T006 del backlog; los sufijos identifican pasos de esas tareas,
no T007+ de otras verticales. **T005 verificada localmente** en dominio, SQL y
HTTPS. T006 y el gate de 002 siguen pendientes. [Evidencia T005](session-t005-api.md).

## Fase 1 — Setup

- [x] T005-A Registrar gate funcional local y CI diferida por instrucción del propietario en specs/001-foundation/gate-review.md; verificar Rust/target/Spec Kit y generar diseño trazable en specs/002-catalog/plan.md y documentos relacionados.

## Fase 2 — Fundamentos de seguridad y persistencia (antes de activar rutas)

No bloquea tests/tipos puros de dominio; bloquea adaptadores y entrega de historias.

- [x] T005-B Escribir pruebas PostgreSQL reales en crates/persistence/tests/catalog.rs: sin contexto/inactivo/A contra B, FK compuestas, grants por columna, FORCE RLS, ledger inmutable y conexión reutilizada; extender test Data API en xtask/src/postgres.rs para todas las tablas nuevas.
- [x] T005-C Crear supabase/migrations/202612170001_catalog.sql según specs/002-catalog/data-model.md (BIGINT >=0, reserved <= on_hand, SKU único tenant incluso inactivo, canal/alias único, actor y FK tenant); extender ledger Rust en xtask/src/postgres.rs y copia de migraciones en xtask/src/clean.rs sin cambiar migraciones 1/2. Comprobar aplicación y replay sin reset.

## Fase 3 — US1 / P1: catálogo (T005 + UI T006)

Prueba independiente: OWNER crea producto/variantes y busca por SKU/nombre;
SELLER consulta, SKU único por tienda y carrera por cupo permite un solo ganador.

- [x] T005-D [US1] Escribir primero crates/domain/tests/catalog.rs: SKU trim+ASCII mayúsculas 1–64 bytes A–Z/0–9/._-, precio i64 >=0, producto trim 1–120 y talla/color trim 1–40 caracteres sin controles; implementar tipos privados validados en crates/domain/src/catalog.rs sin deps nuevas.
- [x] T005-E [US1] Añadir pruebas de concurrencia/rollback a crates/persistence/tests/catalog.rs para producto+variante+inventario 0/0, SKU duplicado A/válido B, FREE 20 activas, baja libera cupo, carrera por último cupo y reactivación; probar idempotencia payload igual/distinto y reintento tras revocar membresía.
- [x] T005-F [US1] Implementar puertos en crates/application/src/catalog.rs y adaptador en crates/persistence/src/catalog.rs: OWNER activo, advisory lock de capacidad por tenant antes del conteo y lectura de plan, snapshots idempotentes, auditoría atómica, desactivar/reactivar sin DELETE; sin UPDATE de planes.
- [x] T005-G [US1] Extender crates/contracts/src/catalog.rs, contracts/openapi.json y tests/foundation/tests/catalog.rs con contratos estrictos de productos/variantes, normalización, q <=120 caracteres, límite 20/1–50, cursor UUID y errores; añadir handler autenticado/CSRF en apps/api/src/catalog.rs y dispatcher, manteniendo 404 invisible/403 rol/409 cuota o duplicado.
- [ ] T006-A [US1] Crear apps/web/src/catalog.rs y rutas en apps/web/src/lib.rs: catálogo/búsqueda, precio PEN entero, físico/reservado/disponible y cuota, alta OWNER y desactivar/reactivar; SELLER solo consulta, sin UI de fotos.

## Fase 4 — US2 / P1: ajustes (T005 + UI T006)

Prueba independiente: ajuste físico con motivo produce un movimiento; no puede
reducir por debajo de reserved ni duplicarse al reintentar. Solo OWNER.

- [x] T005-H [US2] Escribir primero crates/domain/tests/inventory.rs para balance on_hand >= reserved >=0, ajuste positivo/negativo, delta cero, límite exacto reservado y overflow i64; implementar crates/domain/src/inventory.rs con campos privados, checked_add y resultado inmutable. No añadir operaciones de reservas.
- [x] T005-I [US2] Extender crates/persistence/tests/catalog.rs: fixture 5/3 rechaza -3 sin efectos y acepta -2; dos retiros de última unidad, rollback tras UPDATE, idempotencia con snapshot original y SELLER denegado. Test-support no accesible desde API.
- [x] T005-J [US2] Implementar ajuste en crates/application/src/catalog.rs y crates/persistence/src/catalog.rs: OWNER vigente, inventario FOR UPDATE, variante activa, motivo trim 1–200 sin controles, delta !=0, cálculo Rust y commit conjunto inventario/movimiento/auditoría/clave.
- [x] T005-K [US2] Extender crates/contracts/src/catalog.rs, contracts/openapi.json, apps/api/src/catalog.rs y tests/foundation/tests/catalog.rs para POST adjustments y GET movements; overflow/insuficiente 409, delta cero 422, CSRF/rol y cross-tenant negativos.
- [ ] T006-B [US2] Añadir formulario de motivo/ajuste y movimientos en apps/web/src/catalog.rs: reintento misma intención conserva UUID, éxito refresca disponible, conflicto no pierde formulario; no autorización basada solo en ocultar controles.

## Fase 5 — US3 / P2: clientes (T006)

Prueba independiente: alias/canal duplicado exige reutilizar registro; no altera
contacto, mientras otra tienda puede registrar el mismo alias sin filtraciones.

- [ ] T006-C [US3] Escribir pruebas de normalización trim+lowercase Unicode de alias 1–80 caracteres sin controles, canal TIKTOK/INSTAGRAM/WHATSAPP/MANUAL, nombre opcional trim 1–120/contacto opcional trim 1–80 sin controles en crates/domain/tests/customers.rs; implementar crates/domain/src/customers.rs.
- [ ] T006-D [US3] Extender crates/persistence/tests/catalog.rs y tests/foundation/tests/catalog.rs: duplicado normalizado 409, otro canal/tenant válido, búsqueda literal paginada, OWNER/SELLER activos, cliente ajeno/inactivo invisible y replay sin sobrescritura.
- [ ] T006-E [US3] Implementar alta/consulta cliente en crates/application/src/catalog.rs, crates/persistence/src/catalog.rs, crates/contracts/src/catalog.rs, contracts/openapi.json y apps/api/src/catalog.rs: idempotencia, UNIQUE tenant/canal/alias, parámetros escapados, sin edición/borrado.
- [ ] T006-F [US3] Añadir vista clientes a apps/web/src/catalog.rs: búsqueda alias/canal, alta con contacto opcional, selección explícita del existente tras duplicado, sin contactos reales ni PII en logs.

## Fase 6 — Verificación transversal y gate

- [ ] T006-G Ampliar apps/web/tests/components.rs y tests/foundation/tests/catalog_e2e.rs: tres historias reales en desktop/móvil 390 px, teclado/foco, carga/error/vacío/cuota, regresión 001 y runtime sin errores; automatización Rust con WebDriver existente sin scripts JS propios.
- [ ] T006-H Integrar suites nuevas en xtask/src/auth.rs y .github/workflows/ci.yml sin deploy ni ejecución remota durante bloqueo; ejecutar checks/clippy/tests por target, builds Trunk/Worker, OpenAPI, Data API y stack limpio real. Actualizar specs/002-catalog/quickstart.md y evidencia, registrar auditoría y CI diferida sin aprobarlas por inferencia.
- [ ] T006-I Revisar gate completo y resultados en specs/002-catalog/gate-review.md; mantener 003 cerrada, CI pendiente explícita y sin despliegue. No marcar T005/T006 completas antes de las historias y evidencias correspondientes.

## Dependencias y entrega incremental

A → diseño. D y H (pruebas/tipos puros) pueden completarse antes de B/C.
B → C → E → F → G → UI A; H + F → I → J → K → UI B.
Clientes C/D/E/F requieren fundamentos B/C; la historia no requiere ajustes.
Las tres historias → G/H/I transversal. No ejecutar una ruta aún sin su RLS,
contrato y pruebas de rechazo. Primera entrega: diseño, D y H; siguientes:
persistencia/API de T005, luego T006. Ninguna entrega parcial pasa gate 002.

## Oportunidades independientes

Tras el diseño, los tests de SKU y balance están en archivos distintos; se pueden
revisar de forma independiente. Después de fundamentos, pruebas de clientes y
componentes de catálogo también son separables. Ejemplos por historia: US1 tests
DTO y UI estática; US2 fixtures SQL y prueba de formulario; US3 validación alias
y caso E2E de duplicado. Se trabaja secuencialmente en esta sesión, sin subagentes
ni marcas [P] que impliquen independencia de cambios en archivos compartidos.
