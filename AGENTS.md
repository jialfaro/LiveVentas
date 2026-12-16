# AGENTS.md — instrucciones para Codex
## Objetivo
Construir LiveVentas por verticales SDD; no implementar todo en una sesión. Leer README, docs/PRD.md, .specify/memory/constitution.md, docs/architecture/domain.md, docs/architecture/c4.md, docs/adr/* y la spec activa.
## Prioridad y alcance
1. Constitución + invariantes > ADR > especificación activa > plan y tareas.
2. Si se contradicen o cambia alcance/hosting, reportar y solicitar decisión; no sobrescribir documentos base sin ADR.
3. Usar GitHub Spec Kit si está instalado (skills de Codex); si no hay acceso a red, producir plan/tasks Markdown manualmente, explicar limitación y continuar solo con aprobación del usuario.
4. Trabajar vertical 001 primero. No abrir 002 hasta pasar gate 001. No contratar recursos ni solicitar secretos sin necesidad.
## Stack
- Frontend íntegramente Rust: Leptos CSR + leptos_router, Trunk, wasm32-unknown-unknown, UI responsive. Incluye /admin para operador de plataforma (fase 005), con módulos y navegación independientes del comercio. Usa web-sys/gloo u otra crate compatible para Fetch, no SDK JS de auth.
- Backend Rust con workers-rs y Cargo workspace; dominio portable, adaptador Wasm separado. Revisar compatibilidad antes de agregar crate. Usar versionado/lockfiles y toolchain reproducible.
- Backend administrativo en Rust en módulo operator de la misma API, con rutas /v1/operator/*, roles dedicados y auditoría. Admin web Leptos; CLI Rust (clap + reqwest) solo si aporta valor. No acceso SQL directo desde UI/CLI.
- Regla única: todo código propio de aplicación, API, administración, lógica, integraciones, pruebas y automatizaciones en Rust. No escribir ni añadir React, PHP, JavaScript/TypeScript ni Python como código aplicativo o scripts de negocio. HTML/CSS, SQL declarativo/consultas parametrizadas (DDL, RLS, constraints, locks y DML; transacciones orquestadas en Rust), TOML/YAML/JSON y comandos declarativos CI son excepciones técnicas; el JS de enlace generado por Trunk/wasm-bindgen/worker-build y herramientas oficiales externas no son código de negocio. Evitar npm como gestor de dependencias del frontend; Wrangler puede requerir su propio runtime/CLI.
- PostgreSQL/Supabase Auth/RLS/Storage opcional. Migraciones reproducibles; evaluar tokio-postgres + Workers sockets/Hyperdrive Free (sin caché) en 001. Rust orquesta transacción con locks, sin funciones procedurales de negocio. Rol DB privado no propietario/sin BYPASSRLS; contexto transaccional de identidad verificada (jamás del cliente), RLS y pruebas de pool. No exponer tablas operativas en Data API. Si spike no pasa, detener y pedir decisión antes de introducir RPC SQL procedimental o cambiar hosting. El Worker transmite token de usuario para Auth/Storage, no service_role. 
## Calidad
- APIs /v1, OpenAPI validada; DTO serde en crates/contracts, sin entidades privilegiadas compartidas; errores coherentes, paginado, ids UUID y timestamps UTC; montos enteros PEN. Escribir tests primero de invariantes de stock y reservas.
- RLS y FK compuestas, grants, roles, pruebas de acceso cruzado mediante API y acceso directo DB. Evitar logs con JWT/PII.
- Tests: cargo fmt/check/clippy/test por crate/target; frontend trunk build y pruebas de componentes Wasm (wasm-bindgen-test); worker-build y wrangler dev con pruebas HTTP; integración Rust con PostgreSQL/Supabase local, E2E escrito en Rust (WebDriver mediante fantoccini/thirtyfour a evaluar). Separar features browser/worker/native y no forzar un cargo test --workspace si no soporta todos los targets. Usar cargo xtask o binario Rust para tareas repetibles. Documentar comandos reales y resultados.
- No dejar mock como implementación real ni afirmar test no ejecutado. Mock para demos claramente identificado y jamás usado en producción.
- Dependencias con versiones fijadas, .env.example sin secretos, gitignore para .env/.dev.vars/keys, CI con límites y sin auto-deploy. No importar assets externos con licencia incierta, no usar datos reales.
## Acciones prohibidas sin autorización explícita
Creación o modificación cloud real/planes pagos, publicar URL, cargar datos reales, enviar mensajes a clientes, cobrar, cambiar Git remoto/empatar con otro proyecto. Despliegue requiere aprobación específica y checklist. No ejecutar escrituras destructivas ni borrar migraciones ya aplicadas.
## Entrega al cerrar cada sesión
Reportar archivos modificados, spec/tarea y estado, comandos ejecutados/resultado, riesgos y próximos pasos; actualizar tareas solo verificadas. Solicitar confirmación si cambia ADR o no puede cumplirse requisito de seguridad. No hacer commit/push remoto sin instrucción. Mantener el alcance explícito.
