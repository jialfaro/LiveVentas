# Evidencia de implementación T001/T002 — 2026-12-16

Estado: T001/T002 verificadas localmente. T003/T004 y gate 001 pendientes.
Autorización de continuación recibida del propietario. Solo fundamentos técnicos;
no se implementó Auth, onboarding, catálogo, ventas, reservas o administración.

## Cambios

- Workspace: apps/api, apps/web, crates/contracts y tests/foundation. DTO serde
  públicos HealthResponse y ApiError con UUID; no entidades ni credenciales.
- API Worker: GET /v1/health status=ok, 404 JSON para API desconocida, 405/Allow
  para métodos no admitidos. No-store, nosniff y UUID de correlación generado en
  servidor. Assets y API mismo origen, /v1 y /v1/* worker-first.
- Web Leptos CSR/Router: / y /fundamentos, español, layout flexible, foco visible,
  enlace health y declaración de que Auth/tiendas aún no están disponibles.
  Sin pantallas de negocio simuladas. Paquetes domain/application/persistence se
  añadirán con comportamiento real en T003/T004; no se crearon stubs vacíos.
- Harness Rust: check-repository para capas, lenguajes, archivos env, patrones de
  credenciales y configuración CI; build-api/build-foundation y test-http.
  Test-http exige 8788 libre, arranca Wrangler local, ejecuta integración y cierra
  el servidor con SIGINT; no reutiliza un servicio ajeno ni usa DB.
- Contrato incremental contracts/openapi.json: solo health y errores actuales,
  parseado con openapiv3 2.2.0 y referencias locales comprobadas.
- CI: workflow_dispatch exclusivamente, dos jobs con timeout/concurrencia,
  contents read, acciones oficiales fijadas por SHA y sin credenciales persistidas.
  Herramientas/browser fijados; sin deploy, artifacts ni ejecución GitHub en esta
  sesión. Comandos equivalentes ejecutados en macOS; Ubuntu del workflow no se
  certifica por ese resultado local.
- .env.example con placeholders y .dockerignore. Trunk exige lockfile en apps y
  PoC. Cargo.lock resuelto realmente; no se modificó el toolchain del proyecto.

## Resultados reales

Con CARGO_HOME/RUSTUP_HOME/PATH del proyecto exportados:

| Comando | Resultado |
|---|---|
| Spec Kit check-prerequisites --require-tasks --include-tasks | 0, misma spec canónica; sin checklists ni hooks adicionales |
| cargo fmt --all -- --check | 0 tras aplicar formato |
| cargo clippy --locked -p xtask -p liveventas-contracts -p liveventas-api -- -D warnings | 0 |
| cargo test --locked -p xtask -p liveventas-api -p liveventas-contracts | 0, cinco tests nativos (3 harness + 2 routing); contracts aún sin tests unitarios propios |
| cargo xtask check-repository | 0; guardas estáticas y metadata Cargo |
| cargo xtask check-spikes / build-spikes | 0; PoC web/worker siguen compilando |
| cargo clippy --locked -p liveventas-api --features worker --target wasm32-unknown-unknown -- -D warnings | 0 |
| cargo clippy --locked -p liveventas-web --features browser --target wasm32-unknown-unknown --all-targets -- -D warnings | 0 |
| cargo clippy --locked -p liveventas-foundation-tests --all-targets -- -D warnings | 0 |
| cargo xtask build-foundation | 0; Trunk release y worker-build release con --locked y feature worker |
| cargo test --locked -p liveventas-web --features browser --target wasm32-unknown-unknown --test components | 0, un test Leptos real en Chrome headless, vía wasm-bindgen-test-runner |
| cargo test --locked -p liveventas-foundation-tests --test openapi | 0; parser y referencias OpenAPI; primera resolución actualizó lock y cierre con --locked pasa |
| cargo xtask test-http | 0, dos tests: nueve casos HTTP y tres assets con tipos MIME/cuerpos/tamaños comprobados |
| lsof -nP -iTCP:8788 -sTCP:LISTEN después de test-http | 1, sin listener: servidor temporal cerrado |
| cargo audit | 0 aislado sobre lock final (260 dependencias), con dos advertencias visibles de mantenimiento |

El intento inicial con cargo audit --deny warnings falló por dos advertencias
unmaintained. La política elegida es la estándar de cargo-audit: vulnerabilidades
bloquean; mantenimiento se reporta, sin ignore. No hay afirmación de auditoría
libre de avisos ni de cobertura completa del escáner de secretos.

RustSec: chrono 0.4.46 llega por worker 0.9.0
([RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)); paste 1.0.15
llega por Leptos/either_of/reactive_graph/tachys
([RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)). El informe
indica que no hay actualización correctiva disponible. Revisar upstream antes
del piloto, sin sustituir frameworks automáticamente.

Artefactos release observados, sin comprimir: Worker Wasm 183176 bytes, frontend
Wasm 238494 bytes, loader Worker 21403 bytes. No son métricas cloud ni tiempos de
arranque móvil. No se ejecutó E2E Auth/tiendas ni pruebas RLS/TLS/pool.

## Herramientas e incidencias

Instalaciones locales necesarias: cargo-audit 0.23.0 y wasm-bindgen-cli 0.2.130,
con --locked y --root .tools; runner 0.2.130 y wasm-bindgen-test 0.3.80. ChromeDriver
159.0.8154.107 descargado del catálogo oficial Chrome for Testing para el Chrome
instalado, sin cambiar perfiles ni ajustes de Safari. SHA256 del ZIP Mac arm64:
11c6a23e0ec2d2673f47c2fe2dd03ead70078bc394af1a1c3efb3ebacaef563c.
Es un hash observado; no se presenta como checksum oficial independiente.

Los locks oficiales de instalación de herramientas mostraron versiones yanked y
avisos de incompatibilidad futura en dependencias de esas herramientas; no se
silenciaron ni se confunden con vulnerabilidades del Cargo.lock de la aplicación.

Una consulta inicial de cargo sin exportar el entorno local hizo que rustup
autoinstalara Rust 1.100.1 también en su ubicación predeterminada fuera de .tools.
Se informó al usuario y todas las operaciones siguientes usaron el entorno del
proyecto. No se eliminaron instalaciones ni se modificaron perfiles globales.

También se corrigieron: compilación del test DOM (JsCast y Drop de UnmountHandle),
Clippy por to_string innecesario y primer build bloqueado por red del sandbox.
Se descargaron los crates faltantes con permisos ampliados y los checks finales
pasaron. No se aceptó ninguna sugerencia de migrar Wrangler a otro CLI.

## Archivos y límites

Modificados/creados en esta sesión: Cargo.toml/Cargo.lock; apps/api/ y apps/web/;
crates/contracts/; tests/foundation/; xtask/Cargo.toml, src/main.rs, nuevos
src/repository.rs y src/foundation.rs; contracts/openapi.json; .github/workflows/ci.yml;
.dockerignore, .env.example, .gitignore; tooling/versions.toml; Trunk.toml del PoC;
README.md; docs/development-environment.md; plan/tasks/quickstart/contracts README,
validation-report y este informe dentro de specs/001-foundation.

Constitución conserva blob 4e49e41130534de557e6ef66521e7407163ef60b. Sin cambios de
ADR, spec, hosting o cuotas. Sin migraciones propias, reset, datos reales, gastos
cloud, recursos remotos, deploy, commits ni push. Supabase y el PoC del usuario
no se detuvieron en esta sesión; solo el Wrangler temporal de pruebas se cerró.

Siguiente trabajo: T003 con adaptador PostgreSQL Rust, transporte TLS, rol privado
no propietario/sin BYPASSRLS, contexto transaccional y pruebas reales de rollback,
aislamiento y reutilización de conexión. Si falla ese spike, detener y solicitar
decisión; no RPC procedural ni cambio de hosting automático. Gate 001 sigue cerrado.
