# Avance local de T007

Rama `003-live-sales`. El gate de 002 pasó localmente y la incidencia de
facturación mantiene CI Linux pendiente. Este incremento implementa el núcleo
portable de venta y las transmisiones. T007 continúa con pedido, cuota y
descuento de stock dentro de PostgreSQL.

## Implementación

- Spec Kit 1.2.2.dev0 del repositorio preparó los artefactos con
  `setup-plan.sh --json`, `setup-tasks.sh --json` y
  `check-prerequisites.sh --json --require-spec --require-tasks --include-tasks`,
  con la rama y carpeta 003.
- `crates/domain/src/sales.rs` valida el carrito, ordena variantes por UUID,
  rechaza líneas duplicadas, protege unidades reservadas y comprueba desborde
  de multiplicaciones y sumas en céntimos. Canal/nombre de transmisión son
  tipos validados.
- `supabase/migrations/202612170002_live_sessions.sql` incorpora dos tablas
  privadas con FORCE RLS, FK de tienda compuestas y permisos por columna.
  El rol de aplicación solo puede cerrar una sesión abierta con su identidad.
  El cierre modifica fecha y actor. Nombre, canal, inicio e historial se conservan.
- `crates/application/src/live.rs`, `crates/persistence/src/live.rs`,
  `crates/contracts/src/live.rs` y `apps/api/src/live.rs` implementan inicio,
  listado paginado y cierre para OWNER/SELLER activos. Operación, auditoría y
  clave se confirman en una sola transacción. El replay de inicio conserva el
  resultado abierto aunque después se cierre. El replay verifica la membresía
  vigente. Un cierre con otra clave sobre una sesión cerrada devuelve 409.
- OpenAPI incluye las tres operaciones. `cargo xtask test-auth` ejecuta
  `--test live` por HTTPS y el job PostgreSQL del workflow manual incorpora
  la prueba nativa de transmisiones.

Se reutilizan TLS, Auth, CSRF y las herramientas fijadas. Los hashes de las tres
migraciones previas coinciden con su ledger. Cuarta migración:
`9964cfa4fd7e012f5c49ca8fbc713c8b9b4e08f3f03158f94c00dfa257bdd693`.
Cargo.lock conserva sus dependencias.

## Verificación

| Comando | Resultado |
| --- | --- |
| `cargo test --locked --offline -p liveventas-domain --test sales` | El primer intento falló por módulo ausente y la implementación pasó los cinco casos. |
| `cargo test --locked --offline -p liveventas-api -p liveventas-domain -p liveventas-application -p liveventas-contracts -p xtask` | Pasaron los tests nativos. |
| `cargo check --locked --offline -p liveventas-domain --target wasm32-unknown-unknown` | Pasó. |
| `cargo test --locked --offline -p liveventas-foundation-tests --test openapi` | Pasó con 20 rutas, 23 operaciones y referencias verificadas. |
| `cargo xtask migrate-foundation` | Cuarta migración aplicada y repetición verificada por SHA256. |
| `cargo xtask test-data-api` | 16 tablas privadas fuera de Data API y pruebas de Auth de control correctas. |
| `cargo xtask verify-clean-foundation` | Exit 0 en `liveventas-clean-0cc10651`. Cuatro pruebas PostgreSQL nuevas, 20 de persistencia en total. Pasaron la prueba HTTPS de transmisiones, Auth, catálogo, tenancy, Chrome de 001/002 y abuso. Trunk y Worker release aprobados. |
| Clippy | Pasó para persistencia nativa, API Wasm Worker con y sin local-development, dominio, aplicación, xtask y pruebas HTTP/contratos. |
| Formato, `cargo xtask check-repository`, `git diff --check` | Pasaron. |

La primera ejecución en stack vacío se detuvo durante el arranque porque Docker
reportó ocupado el puerto 54331. El harness usa 54341 para el gateway aislado y
clasifica diagnósticos desde stdout y stderr sin publicar su contenido. El entorno
habitual mantiene su gateway en 54321.

El gate de 003 requiere terminar checkout, pagos manuales, preparación y entrega,
dashboard, CSV e interfaz. CI Linux se registra pendiente.
