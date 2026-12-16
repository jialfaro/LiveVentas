# 001 — Fundamentos / tienda
P1: OWNER inicia sesión, crea tienda y recibe membresía en una transacción. Puede seleccionar otras tiendas de las que es miembro. P2: OWNER puede añadir SELLER (flujo restringido en piloto; definir correo antes de invitaciones externas).
## Aceptación
- Frontend Leptos Rust CSR compila con Trunk a Wasm; backend workers-rs compila con worker-build y ejecuta con wrangler dev. UI y API mismo origen: /v1 siempre responde JSON API y rutas SPA válidas recargan sin error. No crear código aplicativo en otros lenguajes.
- Spike adaptador PostgreSQL Rust con tokio-postgres/Worker sockets y Hyperdrive binding local: transacción, rollback, queries parametrizadas, contexto transaccional, rol no BYPASSRLS, pruebas A/B de pool y Data API no expuesta. Si falla, detener y consultar antes de aceptar SQL procedural u otro hosting.
- API Rust obtiene sesión mediante Supabase Auth REST; prueba cookies seguras y CSRF, refresh, expiración y logout; no persistir JWT en localStorage.
- Dado usuario sin tienda, al crear una con nombre válido, se crea tenant, OWNER y FREE; reintento idempotente no duplica.
- Dado miembro A y tienda B, toda lectura/escritura sobre B retorna 404/403 sin datos; probar RLS directo y API.
- Token expirado/falso (sesión no renovable) -> 401; SELLER no puede administrar roles/planes; sin sesión no hay datos.
- UI en español, selección de tienda y cierre de sesión. Health no divulga secretos. README reproduce setup local.
## No funcional
Contratos versionados, CI bloquea fallas. Datos sintéticos, no despliegue. Gate: ejecutar pruebas tenant A/B + login + creación de tienda antes de iniciar 002.
