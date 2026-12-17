# Evidencia de la API de catálogo e inventario

2026-12-17 · rama 002-catalog · T005-G/K.

La API publica seis operaciones bajo `/v1/tenants/{tenantId}`. OWNER activo
puede crear productos y variantes, cambiar su estado y ajustar el físico.
OWNER y SELLER activos pueden buscar variantes y consultar los movimientos.
Las páginas muestran un cursor por UUID. El listado de variantes devuelve el
consumo de toda la tienda y el límite del plan incluso cuando el filtro está vacío.
Cada consulta obtiene membresía, filas y cuota de una sola vista de PostgreSQL.
Sin suscripción activa, el listado sigue disponible para miembros activos y
muestra límite cero.

El Worker usa la sesión verificada, CSRF para escrituras, el límite por usuario
de tenancy y TLS hacia PostgreSQL. Las transacciones conservan el rol restringido
y RLS. Las respuestas reutilizan los códigos JSON de 001 y el header Allow se
deriva de las mismas reglas que validan el método. Los contratos y DTO se
concentran en `contracts/openapi.json` y `crates/contracts/src/catalog.rs`.
Las rutas de cliente y la interfaz pertenecen a T006.

| Comprobación ejecutada | Resultado |
| --- | --- |
| `cargo test --locked --offline -p liveventas-api -p liveventas-contracts` | Cinco tests de la API. La prueba nueva de rutas devolvió 404 antes del cambio y pasó con los seis endpoints. |
| `cargo test --locked --offline -p liveventas-foundation-tests --test openapi` | OpenAPI 3.0.3, referencias resueltas, 17 rutas y 18 operaciones únicas. |
| `cargo clippy --locked --offline -p liveventas-api --features worker --target wasm32-unknown-unknown -- -D warnings` | Aprobado. Variante con `worker,local-development` aprobada también. |
| `cargo clippy --locked --offline -p liveventas-persistence --features native,test-support --all-targets -- -D warnings` | Aprobado. |
| `cargo clippy --locked --offline -p liveventas-foundation-tests --test catalog --test openapi -- -D warnings` | Aprobado. |
| `cargo xtask verify-clean-foundation` | Exit 0 en liveventas-clean-18f503cc. Dos pruebas nuevas HTTPS de catálogo, 15 pruebas de PostgreSQL y regresión de Auth, tenancy, Chrome E2E y abuso. Incluyó Trunk y Worker release. |

Los casos HTTPS cubren altas y reintentos, SKU por tienda, búsqueda literal y
paginación, límites de entrada, aislamiento, CSRF, OWNER/SELLER e inactividad.
También cubren el cupo FREE al desactivar/reactivar, retiro mayor al disponible,
delta cero, desborde de i64, snapshots de reintento e historial paginado. La
concurrencia por el último cupo y el piso del stock reservado tienen cobertura
en las pruebas de PostgreSQL.

La primera ejecución limpia pasó. Una repetición en el stack habitual devolvió
429 durante el alta de usuario de la suite Auth antes de llegar a catálogo.
La versión final se ejecutó en otro stack vacío sin tocar los límites.
El stack de prueba se detuvo y conservó sus volúmenes.

Los comandos usan el entorno local del quickstart. `cargo xtask test-auth`
incorpora `--test catalog`, por lo que el workflow manual existente lo ejecutará
cuando se reanude CI. CI Linux sigue pendiente por el bloqueo de facturación
comunicado. La entrega es local y conserva Rust Full Stack, la arquitectura de
001 y el presupuesto cero.
