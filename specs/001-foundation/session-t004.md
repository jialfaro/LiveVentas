# Evidencia T004 — Auth, tiendas y SELLER

Estado: **T004 implementada y verificada localmente**; T001–T004 completas según
sus pruebas locales. Gate local listo para revisión de entrega; no se inició 002.
No se certifica Hyperdrive remoto, Linux CI ni un entorno de producción.

El propietario aprobó P2 explícitamente: solo OWNER añade por UUID a un usuario
existente como SELLER, sin correos/invitaciones y bajo cuota. FREE sigue incluyendo
un miembro (OWNER). Commit/push autorizados previamente al repositorio indicado.
No se modificaron constitución, spec canónica, ADR, hosting ni lenguaje obligatorio.

## Comportamiento implementado

- BFF Rust sobre Auth REST real: signup, confirmación por código de Mailpit, login,
  session, refresh y logout. Identidad obtenida de `/auth/v1/user` antes de SQL.
  Sin service_role, API admin Auth ni decodificación de JWT como autorización.
- Cookies __Host-lv_access/refresh/csrf: Secure, HttpOnly, SameSite=Strict, Path=/,
  sin Domain; máximo 3800 bytes por valor. Access hasta 3600 s, refresh/nonce hasta
  7 días. Tokens nunca en DTO público, URL, UI, localStorage ni logs propios.
- CSRF HMAC con nonce HttpOnly, Origin exacto y header en todas las mutaciones,
  incluidas auth. Login/confirm rotan nonce; refresh conserva nonce para pestañas
  concurrentes. GET session suministra CSRF también en header de un 401.
- Auth y tiendas requieren HTTPS. Excepción HTTP de Supabase solo en feature
  local-development y host 127.0.0.1. DB local exclusivamente 127.0.0.1 con TLS
  obligatorio; build worker normal mantiene conector TLS estricto y binding remoto
  sin configurar/provisionar. Sin fallback NoTls en API.
- Auth limita por IP con clave HMAC; tenancy por UUID verificado. Bindings locales
  60/min y 120/min; no son límites globales estrictos. Auth usa no-store, redirects
  manuales rechazados y timeout total 10 s con AbortController; cuerpo <=64 KiB.
- JSON de entrada estricto <=4096 bytes; email ASCII normalizado <=254 bytes,
  contraseña 12–128 bytes. Nombre trim, 1–80 caracteres sin controles; slug UUID,
  timezone Lima, TTL 1440. No rol, plan ni actor del body en onboarding.
- Tenant + OWNER + FREE + capacidad + auditoría + idempotencia se confirman juntos
  desde Rust. Lock transaccional por usuario/key; mismo nombre normalizado devuelve
  el mismo 201, body distinto 409. Fallo intermedio revierte todo.
- Listado propio paginado (20 por defecto, 1–50, cursor UUID base64url opaco),
  selección activa y proyección de suscripción. Ajena/inactiva: 404; sin sesión: 401.
- P2 valida OWNER, bloquea capacidad, inserta SELLER, incrementa contador con
  RETURNING comprobado, audita y guarda idempotencia en un commit. Último cupo no
  se duplica; SELLER no administra roles ni planes. No búsqueda de correos ajenos.
- UI Rust Leptos en español: registro/código/login, vacío/error/carga, onboarding,
  selector, UUID propio, cuota antes de guardar y logout. Desktop y 390 px; labels,
  foco visible y controles nativos. Sin catálogo, stock, ventas, reservas o admin.
- OpenAPI 3.0.3: once paths/doce operaciones, referencias/operationId comprobados;
  respuestas reales se deserializan contra DTO públicos con deny_unknown_fields.

## Esquema y reproducibilidad

Migración nueva `202612160002_tenancy_capacity.sql`: member_capacity y
membership_requests, propiedad migrador, FORCE RLS, grants mínimos, sin permisos
anon/authenticated ni Data API. No procedimientos SQL de negocio. No UPDATE de
idempotencia: resultado final insertado bajo lock. Membership SELECT sigue propia;
no se intenta contar todos los miembros mediante esa policy.

Ambas migraciones aplicadas son inmutables y se verifican en ledger:

| Migración | SHA256 |
|---|---|
| 202612160001 | 33af5aee59de8aa2bdeb9067125febed419cfac77be5103b1fd7988b215b2b7c |
| 202612160002 | 1da55c0634087ca8ec8b984adf4aa1a1928dd05be15bb2cefc5d027b695c8d62 |

`verify-clean-foundation` inició un segundo stack **real y vacío**
`liveventas-clean-2472783a`, puertos 54331/54332/54334 solo loopback. Confirmó
ausencia inicial de esquema/roles propios, activó TLS, aplicó ambas migraciones y
fixtures sintéticas, y ejecutó RLS/onboarding + Auth/API/E2E/abuso sobre ese stack.
Se detuvo con volúmenes conservados; se restauró la configuración dev del habitual.
No reset, no-backup, borrado de migraciones ni datos reales. Cada nueva ejecución
usa otro project_id y conserva su volumen local; no es una prueba de backup/restore
de producción. Reutiliza herramientas y CA dev ya preparadas, no una instalación
limpia del sistema operativo. Claves en directorios .tools con permisos 700/600.

## Comandos ejecutados y resultado real

Todos con CARGO_HOME/RUSTUP_HOME/PATH locales indicados en README; --locked salvo
resolución offline inicial al añadir crates propios al workspace.

| Comando/suite | Resultado |
|---|---|
| Spec Kit check-prerequisites e integration status | 0; misma spec 001, integración genérica, sin hooks/checklists adicionales |
| supabase config validate | 0; plantilla y config válidas sin warnings; reinicio solo del stack habitual conserva volumen |
| cargo xtask migrate-foundation | 0; migración nueva aplicada y ambas verificadas por hash al repetir |
| cargo test -p liveventas-domain | 0; nombre normalizado y límite de miembros (dos tests) |
| cargo test -p xtask -p liveventas-api -p liveventas-domain -p liveventas-application -p liveventas-contracts | 0; nueve tests nativos de seguridad, routing, dominio y harness |
| cargo test -p liveventas-persistence --features native,test-support --test rls --test onboarding | 0; tres tests reales: TLS/RLS/contexto, rollback de cada tabla y último cupo concurrente |
| cargo xtask test-auth | 0; Auth, tenancy, E2E y abuso (cuatro tests reales). Expirado re-firmado solo por harness local, falso, refresh concurrente, logout, CSRF, contrato DTO y 429 |
| cargo xtask verify-clean-foundation | 0; tres tests DB y cuatro HTTP/browser sobre otro stack nuevo; detenido y habitual conservado |
| cargo test -p liveventas-web --features browser --target wasm32-unknown-unknown --test components | 0; dos componentes en Chrome headless, labels y foco de teclado |
| cargo test -p liveventas-foundation-tests --test openapi | 0; parser OpenAPI, referencias y doce operationId únicos |
| cargo xtask test-rls-worker | 0; regresión RLS real por Worker |
| cargo xtask test-data-api | 0; Auth reconoce A/B; ocho tablas privadas fuera del perfil público, sin sesión/token falso denegados |
| cargo xtask test-db-constraints | 0; FK compuesta 23503, unicidad 23505, dinero no negativo 23514 |
| cargo xtask build-foundation / build-auth | Builds release UI y Worker por sus features; variante local separada del build normal |
| cargo xtask test-http | 0; dos tests, catorce casos HTTP y assets, incluidas recargas de cinco rutas UI |
| fmt, clippy por native/worker/browser y check-repository | 0; targets separados, -D warnings; scanner de patrones conocidos, no garantía absoluta de ausencia de secretos |
| cargo audit | 0, 299 dependencias; dos warnings unmaintained chrono/paste conservados visibles, sin ignores |

Screenshots de la prueba real: test-results/foundation-desktop.png y
foundation-mobile.png (ignoradas, datos sintéticos). WebDriver W3C controlado por
Rust/curl: sin execute_script ni scripts JS propios. Perfiles Chrome efímeros,
sin tocar perfil personal ni llavero; versiones 159 y runner Wasm ya fijadas.
La confianza TLS se limita a CA explícita en curl/Node o sesión de prueba Chrome.

Los primeros tests fallaron antes de la implementación. Incidencias corregidas:
redirect=error rechazado por workerd local (manual + rechazo de 3xx), lifetime del
timeout, closures Copy de Leptos y mínimo de ancho de Chrome al redimensionar
(emulación móvil real). Las ejecuciones fallidas no se cuentan como aprobadas.
El control positivo detectó que el emisor usa ES256: la prueba de expiración usa
explícitamente la firma legacy HS256 local, confirma primero 200 con claims vigentes
y después 401 al cambiar solo exp. No se cuentan rechazos por firma como expiración.
Esto solo pertenece al harness; el BFF no implementa un verificador JWT propio.
La auditoría inicialmente no pudo resolver DNS en sandbox; pasó con acceso de red.

## Archivos y límites pendientes

Creados: crates/domain, crates/application, persistence/src/tenancy.rs y test
onboarding; módulos API auth/http/security/tenants y UI console; tests Rust
auth/tenancy/e2e/abuse/support; xtask auth/clean; migración 2, plantilla HTML de
correo, plantilla TOML local y diseño/evidencia T004.

Actualizados: Cargo.toml/lock y manifiestos por crate; DTO/OpenAPI; wiring/routing
API/web, CSS/componentes; harness/guardas/tests de regresión; config Supabase;
workflow manual, .env.example; README, entorno, guía Supabase y artefactos Spec Kit.
Constitución conserva blob 4e49e41130534de557e6ef66521e7407163ef60b; ADR/spec intactos.

CI manual ampliada con Chrome/Trunk, suites Auth y stack nuevo; **no se ejecutó en
GitHub ni se certifica Linux por resultados del Mac**. Sin auto-deploy ni recursos
pagos. Pool/caché/TLS Hyperdrive remoto siguen pendientes antes de piloto autorizado.
Un access JWT capturado puede seguir válido hasta expirar tras logout; se revoca
refresh y se limpian cookies, no se promete revocación inmediata del access token.
Las futuras bajas/cambios de plan deben bloquear capacidad y mantener contador;
no implementados aquí. Las fixtures privilegiadas solo preparan escenarios sintéticos
locales; ninguna ruta de aplicación adopta esos permisos.

Sigue revisar esta entrega/gate local antes de abrir 002. Ningún despliegue,
proyecto cloud, contratación, cobro, dato real ni mensaje externo realizado.
