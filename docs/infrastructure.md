# Infraestructura, límites y transición
Consulta de documentación oficial: 16-12-2026. Límites son por cuenta/proyecto según proveedor, cambian; comprobar en dashboard antes de desplegar. Objetivo $0 cloud durante desarrollo/piloto, no garantía; gastos de dominio, correo y operación excluidos.
| Componente | Inicial | Límite observado / decisión |
|---|---|---|
| Cloudflare Workers Free | API Rust/Wasm + assets Leptos/Wasm, incluyendo panel /admin | 100,000 solicitudes dinámicas/día, 10 ms CPU/invocación, 128 MB; medir runtime y subrequests. Assets estáticos pueden servirse en Workers sin coste de solicitudes según documentación. |
| Cloudflare Pages (alternativa) | Leptos CSR estático (Trunk) | 500 builds/mes Free. |
| Hyperdrive Free (spike 001) | Pool PostgreSQL para driver Rust | 100,000 consultas/día según tarifa oficial; desactivar caché para datos privados, revisar cuotas y conexiones. No aprovisionar antes de autorización. |
| Supabase Free | PostgreSQL, Auth, Storage opcional | 500 MB BD, 50,000 MAU, 5 GB egress + 5 GB cached egress, 1 GB archivos, 2 proyectos activos; pausa después de 1 semana de inactividad. |
| Auth email | Supabase | SMTP predeterminado limitado a 2 correos/h y destinatarios del equipo; configurar SMTP propio o Send Email hook antes de usuarios externos. No desactivar confirmación para eludirlo. |
| Herramientas Rust CLI/xtask | Máquina local / CI | No requieren proveedor. |
| GitHub Actions | CI en repo privado | Cuota depende del plan; desactivar gastos extra y controlar minutos/artefactos. |
| R2 | No activo en MVP | Se evaluará para imágenes cuando el storage/egress crezca; evitar alta de producto facturable sin aprobación. |
## Despliegue Rust
Trunk compila UI a assets estáticos Wasm con cargador JS generado; worker-build compila API Rust Wasm. Un Worker con assets.run_worker_first para /v1 y /v1/* y fallback SPA sirve app y admin sin segundo proveedor. Node/npm, si Wrangler los requiere, son tooling de proveedor, no código de aplicación. Antes de piloto medir CPU, memoria, tamaño comprimido del Worker y bundle móvil con build release y rutas reales.
## Controles
1. Desarrollo local primero: no crear cuenta, credencial de pago, proyecto cloud ni deployment real automáticamente. Separar dev/pilot; no usar datos productivos en local.
2. Configurar alertas operativas al 50%, 70%, 85% de límites aplicables; revisar diariamente en piloto. Si no hay métricas exportables gratis, registrar uso desde dashboards. Umbral 70% sostenido: optimizar; 85% o requisito de fiabilidad: presentar opción de upgrade y costo antes de solicitar aprobación.
3. Presupuesto mensual inicial $0; no asumir que alertas son topes. Revisar billing, limitar tamaño de fotos (p. ej. 300 KiB), paginar listados, rate limit, evitar polling agresivo, reducir builds; deshabilitar funcionalidades opcionales antes de sobrecostos.
4. Free no garantiza SLA/backups de producción. Respaldar con pg_dump usando acceso autorizado, cifrar y almacenar fuera del repo, realizar prueba de restauración. Frecuencia objetivo diaria en piloto (RPO 24 h, RTO 4 h como hipótesis) y exportación tenant. Proteger PII y definir retención. 
5. Migración a pago: contratar solo con aprobación y cálculo total + impuestos. Supabase Pro publicado desde USD 25/mes, con backups diarios de 7 días según fuente; verificar precio actual al migrar. Workers Paid solo ante necesidad de límites/CPU; proteger presupuesto/uso. Si se requiere Rust nativo con Axum/Leptos, evaluar contenedor o VM pequeña cuando exista MRR suficiente; no activar costos automáticamente. No prometer Always Free para producción con SLA.
6. Antes de monetizar: revisar términos comerciales, políticas de privacidad y tratamiento de datos, soporte, impuestos y comprobantes con asesoría local si corresponde. No integrar cobros recurrentes hasta seleccionar y verificar proveedor/permisos.
## Fuentes oficiales
- https://book.leptos.dev/getting_started/index.html
- https://book.leptos.dev/deployment/csr.html
- https://developers.cloudflare.com/workers/languages/rust/
- https://developers.cloudflare.com/workers/static-assets/binding/
- https://developers.cloudflare.com/hyperdrive/platform/pricing/
- https://developers.cloudflare.com/hyperdrive/examples/connect-to-postgres/
- https://developers.cloudflare.com/hyperdrive/concepts/query-caching/
- https://developers.cloudflare.com/workers/platform/limits/
- https://developers.cloudflare.com/workers/platform/pricing/
- https://developers.cloudflare.com/pages/platform/limits/
- https://developers.cloudflare.com/pages/migrate-to-workers/
- https://supabase.com/pricing
- https://supabase.com/docs/guides/auth/auth-smtp
- https://supabase.com/docs/guides/auth/rate-limits
- https://docs.github.com/en/billing/concepts/product-billing/github-actions
- https://developers.cloudflare.com/r2/pricing/
