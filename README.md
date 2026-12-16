# LiveVentas — Starter SDD para Codex
Paquete de planificación v0.2 — Rust end-to-end · 16 dic 2026. Nombre provisional. **No es una aplicación ejecutable:** contiene especificaciones listas para iniciar construcción. No hay repo remoto, hosting, despliegue ni credenciales. Sustituye la versión inicial; si ya comenzaste a codificar, no borres nada: revisa el diff y migra con un ADR.
## Decisiones iniciales
SaaS multi-tenant de ventas y reservas de ropa para Perú. **Rust como único lenguaje de programación de código propio**: storefront interno/ventas y panel administrador Leptos CSR + WebAssembly, API y administración de plataforma en workers-rs, crates compartidos y herramientas Rust. Supabase/PostgreSQL, autenticación REST y RLS. Cloudflare Workers sirve el build estático y el API en un mismo origen. ADR-001 documenta la decisión; SQL declarativo y consultas parametrizadas, HTML/CSS y configuración son excepciones técnicas necesarias, no un segundo stack aplicativo. El JS que generan wasm-bindgen/Trunk/worker-build no se escribe ni mantiene manualmente. Priorizar transacciones orquestadas por Rust usando tokio-postgres/Hyperdrive Free (spike y RLS obligatorios). Si ese camino falla, consultar antes de añadir SQL procedimental.
## Arranque con Codex en tu Mac
1. Descomprime el ZIP dentro de tu carpeta de proyectos y abre **LiveVentas_Codex** en Codex Desktop como proyecto local; evita mezclarlo con proyectos de BIM o repos existentes.
2. En Codex, pega completo el contenido de prompts/01-iniciar-codex.md.
3. Revisa su plan y el spike de compilación Rust/Wasm; aprueba solo la vertical 001. Revisa pruebas antes de seguir con 002–005.
4. Si después quieres versionar remotamente, crea un repositorio privado nuevo, añádelo explícitamente como origin y sube solo tras revisar secretos. No hay que crear GitHub ni servicios cloud para empezar.
## Spec Kit opcional (si Codex tiene terminal con acceso a red)
Documentación actual: https://github.github.com/spec-kit/installation.html y https://github.com/github/spec-kit/blob/main/docs/integrations/codex.md.
Con uv instalado, en el directorio raíz:
```bash
git init
uv tool install specify-cli
specify version
specify init --help
# Este directorio no está vacío: revisar cambios y conservar documentos antes de init.
specify init --here --integration codex
```
Si solicita confirmar directorio existente, revisar y aceptar solo si preserva los archivos; versionar el paquete antes de forzar cualquier init y verificar diff. No uses --force a ciegas. Las versiones recientes instalan skills en .agents/skills; invocar en Codex una a una (ver archivos instalados): $speckit-constitution, $speckit-specify, $speckit-plan, $speckit-tasks, $speckit-analyze, $speckit-implement. No ejecutar comandos de un release distinto sin comprobar help y skills. Mantener la constitución existente, mapear las specs de referencia a las rutas generadas por Spec Kit y evitar crear duplicados contradictorios.
## Prerrequisitos para implementar (Codex los verificará)
Rust estable/rustup + wasm32-unknown-unknown, Cargo, Trunk, worker-build, Wrangler (Node/npm solo si el CLI oficial lo requiere; ningún código aplicativo en JS/TS), Docker y Supabase CLI, uv/Spec Kit opcional, navegador/WebDriver para E2E. Confirmar versiones reales, fijar toolchain, Cargo.lock y versiones de herramientas. No instalar globalmente ni operar Docker si el usuario no autoriza o el entorno no dispone de ellos.
## Estructura objetivo (todavía no creada)
```text
apps/
  web/             # Leptos CSR/Wasm, tienda y /admin por módulos
  api/             # Worker Rust: HTTP, auth, commerce, operator
  admin-cli/       # Rust clap + reqwest, herramienta opcional fase 005
crates/
  domain/          # tipos/reglas Rust independientes del runtime
  application/     # casos de uso y puertos
  persistence/     # adaptador PostgreSQL Rust y transacciones (target específico)
  contracts/       # DTO serde compartidos (no secretos/roles internos)
  ui/              # componentes Leptos reutilizables
xtask/              # automatización, comprobaciones e integración Rust
Cargo.toml         # workspace
rust-toolchain.toml
Cargo.lock
supabase/
  migrations/      # SQL declarativo, DDL, constraints, RLS
  tests/           # pruebas DB
contracts/          # OpenAPI + guía de contratos
docs/               # PRD, C4, ADRs, modelo y backlog
specs/              # verticales y aceptación
.specify/memory/    # constitución
.github/workflows/  # CI, sin auto-deploy
```
## Comenzar por la primera vertical
- docs/PRD.md — alcance y métricas.
- docs/architecture/domain.md — entidades y estados de reserva/pago.
- docs/architecture/c4.md — C1/C2/C3 y límites de confianza.
- docs/adr/ — decisiones a validar.
- specs/001-foundation/spec.md — primer vertical, luego 002 catálogo, 003 venta, 004 reserva con adelanto, 005 suscripciones.
- docs/infrastructure.md — cuotas oficiales y gestión de costo.
- docs/business-model.md — planes tentativos.
- docs/backlog.md — tareas en orden.
- contracts/api-outline.md — contrato base que Codex convertirá a OpenAPI.
- AGENTS.md — instrucciones vinculantes para el agente.
- prompts/01-iniciar-codex.md — primer prompt; prompts/02-reservas.md — prompt de vertical 004.
## Gate antes de piloto
Demostración con usuarios sintéticos, pruebas de concurrencia, RLS, respaldo, límites de planes, pagos manuales y recuperación; autorización explícita antes de desplegar. El registro manual de pago no mueve dinero ni verifica transacciones de Yape/Plin.
