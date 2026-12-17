# LiveVentas — Starter SDD para Codex
Paquete SDD v0.2 — Rust Full Stack. **001 y 002 verificadas localmente**. LiveVentas incluye Auth, tiendas, catálogo, inventario y clientes. CI Linux sigue pendiente por la incidencia de facturación comunicada el 17-12-2026. Desarrollo local con presupuesto cero. [Revisión 001](specs/001-foundation/gate-review.md) · [Revisión 002](specs/002-catalog/gate-review.md) · [Validación Linux](specs/001-foundation/ci-linux.md).

**003 en curso.** La API local gestiona transmisiones y confirma ventas con precios
del catálogo, descuento de stock y cuota mensual. También registra cobros
manuales, controla el despacho y sirve un resumen diario y un CSV privado.
La interfaz de operación y su verificación en navegador siguen pendientes.
[Plan de ventas rápidas](specs/003-live-sales/plan.md).

## Probar Auth y tiendas 001

Después de seleccionar tu tienda, abre **Catálogo** para gestionar variantes y
stock o **Clientes** para buscar y registrar compradores por alias y canal.
[Validación local de catálogo y clientes](specs/002-catalog/quickstart.md).

Desde la raíz con las herramientas locales ya instaladas:

```bash
export CARGO_HOME="$PWD/.tools/cargo"
export RUSTUP_HOME="$PWD/.tools/rustup"
export PATH="$PWD/.tools/bin:$CARGO_HOME/bin:$PATH"
export WRANGLER_SEND_METRICS=false
export WRANGLER_WRITE_LOGS=false
cargo xtask prepare-auth
cargo xtask build-auth
tooling/wrangler/node_modules/.bin/wrangler dev --local \
  --config .tools/foundation-auth/wrangler.toml \
  --https-cert-path .tools/postgres-tls/server.crt \
  --https-key-path .tools/postgres-tls/server.key
```

Abrir https://127.0.0.1:8788/registro. Registrar únicamente datos sintéticos y
obtener el código en Mailpit http://127.0.0.1:54324. Después: crear tienda,
seleccionarla y cerrar sesión. El certificado local requiere aceptación por sitio;
el harness utiliza CA explícita o un perfil Chrome efímero, sin cambiar el llavero.
Detener Wrangler antes de las suites: ellas gestionan sus servidores temporales.
Prerrequisitos DB/TLS/migraciones, pruebas y límites: [quickstart 001](specs/001-foundation/quickstart.md).

Persistencia T003 ya verificada **localmente**: migración privada, TLS, rol mínimo,
RLS A/B, rollback y Data API sin tablas operativas expuestas. T004 añade Auth real,
alta idempotente, selector y cuotas SELLER. Comandos de persistencia en la
[guía del spike](spikes/001-postgres/README.md) y [evidencia T003](specs/001-foundation/session-t003.md).
No se certifica el pool Hyperdrive remoto. Validación remota antes de piloto con autorización separada.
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
## Estructura objetivo (creada parcialmente en 001)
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
