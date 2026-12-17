# Investigación y decisiones técnicas — 001

Fecha: 2026-12-16. Compatibilidad **de compilación Wasm confirmada en los PoC**;
DB, Auth y Hyperdrive aún sin validar. [Inventario e instalación](../../docs/development-environment.md).
La investigación de `speckit-plan` se contrastó con fuentes primarias; no sustituye
los spikes. No se eligió otro lenguaje, framework ni hosting.

Actualización T003: TLS directo Worker y nativo, transacciones/rollback, RLS
privado y acceso Data API A/B comprobados localmente. Ver [informe T003](session-t003.md).
Wrangler local termina TLS de Hyperdrive en su proxy; verify-full y controles
sin/con CA comprueban ese tramo, distinto del Socket directo STARTTLS obligatorio.
NoTls solo en conector local-probe explícito de loopback, no producción ni prueba
de TLS en ese tramo. Pool/caché Hyperdrive remoto y Auth BFF siguen pendientes.

Actualización T004: P2 restringido aprobado. Auth REST real, cookies HTTPS/CSRF,
expiración, refresh concurrente y logout pasan; ver [sesión T004](session-t004.md).
WebDriver evaluado: cliente W3C HTTP escrito en Rust sobre curl ya disponible,
sin scripts JS ni dependencia adicional de runtime. Sesiones Chrome headless
con perfiles efímeros y emulación de 390 px; componentes con wasm-bindgen-test.
Wrangler/workerd local no aceptó redirect=error: modo manual y rechazo de 3xx
mantienen credenciales en el origen configurado. No se habilita seguimiento.

## Toolchain y Wasm browser

Decisión: candidato Rust 1.100.1 estable, Leptos 0.8.23, Router 0.8.17 y Trunk
0.22.2. Fijados en manifiestos y resueltos en Cargo.lock; los builds release pasan.
Leptos CSR usa `wasm32-unknown-unknown`, Trunk y cargador generado. No hace falta
SSR ni una capa JS de Auth. Se separa del Worker aunque compartan target Wasm.

Razón: corresponde a ADR-001 y permite UI Rust estática servida por un mismo
Worker. No se introducen Yew, Dioxus, React ni cargo-leptos/SSR como alternativas
automáticas. Medir bundle release y arranque móvil cuando se pueda compilar.

Fuentes: [Rust estable](https://doc.rust-lang.org/stable/releases.html),
[Leptos](https://docs.rs/leptos/0.8.23/leptos/),
[Router](https://docs.rs/leptos_router/0.8.17/leptos_router/),
[CSR](https://book.leptos.dev/getting_started/index.html),
[Trunk](https://github.com/trunk-rs/trunk/releases/tag/v0.22.2).

## Worker y driver PostgreSQL

Decisión: candidatos worker/worker-build 0.9.0 y tokio-postgres 0.7.19. El adaptador
Worker usa `worker` feature `tokio-postgres`, driver con defaults desactivados y
feature `js`, `Socket`, `connect_raw` y `PassthroughTls`. El driver permite streams
asíncronos sin el runtime Tokio nativo. Su loop de conexión debe ejecutarse en el
executor Worker. El PoC ya compila esta superficie; no se invoca contra una DB real.

El workspace workers-rs de referencia declara MSRV 1.91; el candidato stable lo
supera. Eso no prueba compatibilidad de todos los crates transitivos. No habilitar
Tokio net/multihilo ni TLS OpenSSL nativo en Wasm por unificación accidental de
features. Native tests habilitarán su transporte/runtime por target separado.

Fuentes: [worker](https://docs.rs/worker/0.9.0/worker/),
[worker-build](https://raw.githubusercontent.com/cloudflare/workers-rs/main/worker-build/Cargo.toml),
[MSRV](https://raw.githubusercontent.com/cloudflare/workers-rs/v0.9.0/Cargo.toml),
[ejemplo manifest](https://raw.githubusercontent.com/cloudflare/workers-rs/main/examples/tokio-postgres/Cargo.toml),
[ejemplo Rust](https://raw.githubusercontent.com/cloudflare/workers-rs/main/examples/tokio-postgres/src/lib.rs),
[runtime del driver](https://docs.rs/tokio-postgres/0.7.19/tokio_postgres/).

## Parámetros, TLS y transacciones

Decisión: comenzar con `query_typed` y el equivalente de ejecución tipada dentro de
`Transaction`, con SQL parametrizado y tipos explícitos. La documentación del
driver los recomienda para entornos como Hyperdrive porque evitan viajes separados
de preparación. Comparar con query/prepare en el spike; no concatenar datos ni
activar caché para resolver una incompatibilidad.

La documentación Hyperdrive advierte diferencias entre drivers para prepared
statements nombrados; el ejemplo Rust conserva un comentario ambiguo sobre caché.
Se registra como riesgo a probar, no como incompatibilidad demostrada.

`PassthroughTls` delega STARTTLS al Socket, no equivale a NoTls. Deben comprobarse
TLS efectivo y comportamiento de la DB local: no asumir que Supabase local ofrece
el mismo endpoint TLS del servicio remoto. Si requiere una configuración local
TLS adicional, documentarla sin degradar los requisitos de producción.

Fuentes: [query_typed](https://docs.rs/tokio-postgres/0.7.19/tokio_postgres/struct.Client.html#method.query_typed),
[Transaction](https://docs.rs/tokio-postgres/0.7.19/tokio_postgres/struct.Transaction.html),
[features Hyperdrive](https://developers.cloudflare.com/hyperdrive/reference/supported-databases-and-features/),
[Socket Rust](https://raw.githubusercontent.com/cloudflare/workers-rs/main/worker/src/socket.rs).

## Límite de validación Hyperdrive local

Decisión: T003 usa binding con conexión local, DB real y pruebas de reutilización
de conexión con A/B tras commit/rollback/error. Hyperdrive local conecta directamente
a PostgreSQL y **no activa el pool ni caché del servicio**. No llamarlo certificación
del pool remoto. El servicio real usa pooling por transacción y admite contexto
transaccional; evitar estado o locks de sesión. Caché privada siempre desactivada.

La prueba remota necesita autorización cloud específica antes del piloto. Si se
exige para cerrar 001, el gate queda pendiente hasta decidirlo. Fallo del spike
local bloquea T004; no habilita RPC de negocio SQL, otro hosting ni privilegios.

Fuentes: [desarrollo local](https://developers.cloudflare.com/hyperdrive/configuration/local-development/),
[pooling](https://developers.cloudflare.com/hyperdrive/concepts/connection-pooling/),
[caché](https://developers.cloudflare.com/hyperdrive/concepts/query-caching/).

## Routing mismo origen

Decisión: assets de Trunk y Worker en wrangler local; `run_worker_first` incluye
`/v1` y `/v1/*`, fallback SPA para navegación fuera de API. Probar errores API con
headers fetch y de navegación, rutas SPA directas y assets Wasm. No segundo hosting.
La configuración del PoC no contiene account_id, ruta pública ni binding remoto.

Wrangler 4.174.0 candidato exige Node >=22.19.0; el Node 22.22.3 observado cumple.
Tooling npm aislado en `tooling/wrangler`, sin JS propio ni dependencias frontend.
Wrangler y su lock ya existen; versión 4.174.0 comprobada. Los dos PoC compilan;
la comprobación HTTP de esta revisión falla al conectar con el servidor local.
Esto no valida el comportamiento de routing en ejecución.

Fuentes: [routing SPA](https://developers.cloudflare.com/workers/static-assets/routing/single-page-application/),
[Wrangler release](https://github.com/cloudflare/workers-sdk/releases/tag/wrangler@4.174.0),
[Node requerido](https://raw.githubusercontent.com/cloudflare/workers-sdk/wrangler@4.174.0/packages/wrangler/package.json).

## Auth REST y RLS

Decisión de ADR: BFF Rust verifica usuario antes de contexto DB; cookies HttpOnly,
Secure en HTTPS, SameSite y CSRF; rotación/refresh sin tokens en UI. La guía SDK de
Supabase presupone acceso del cliente a tokens en algunos flujos: no copiar ese
patrón en este BFF. Probar refresh concurrente y fallos reales de proveedor.
Logout limpia cookies y revoca renovación; un JWT previamente emitido puede seguir
vigente hasta expiración si no se incorpora validación adicional de revocación.

RLS requiere rol runtime sin propiedad/BYPASSRLS, schema privado y grants mínimos;
probar bootstrap de OWNER sin recursión ni elevación. Identidad y tenant se fijan
localmente en transacción desde el servidor, no desde headers arbitrarios.
No dar por hecho que conectar como postgres prueba RLS.

Fuentes: [sesiones](https://supabase.com/docs/guides/auth/sessions),
[guía Auth](https://supabase.com/docs/guides/auth/server-side/advanced-guide),
[RLS](https://supabase.com/docs/guides/database/postgres/row-level-security),
[Data API](https://supabase.com/docs/guides/api/securing-your-api).

## Cuotas y decisiones pendientes

Los valores de cuota del inventario previo son referencias para revisar antes
del piloto, no capacidades medidas en esta sesión. Una solicitud transaccional
consume varias sentencias; no equiparar cuota de queries a altas de tienda.
No prometer ajuste a CPU sin medirlo. Sin aprovisionamiento ni uso cloud.

Reconsulta oficial durante este arranque: el desarrollo local de Hyperdrive
conecta directamente a PostgreSQL y no activa pooling/caché remotos. Se conserva
Wrangler para el proyecto existente, sin introducir otro CLI ni TypeScript.
La documentación SPA confirma la necesidad de worker-first en las rutas API
para evitar HTML al navegar directamente. El check local no confirma DB/TLS/RLS.
La página versionada docs.rs de worker 0.9.0 no estuvo accesible desde la herramienta
web; la evidencia actual de compatibilidad de compilación son los builds reales.

P2: OWNER ocupa el único miembro FREE. Propuesta para aprobación: alta restringida
de SELLER ya registrado, cuota vigente, fixtures de plan con capacidad. No enviar
invitaciones externas, modificar FREE ni implementar panel de suscripciones.
E2E Rust: SafariDriver ya existe, pero falta verificar permiso y compatibilidad
con fantoccini/thirtyfour antes de fijar driver/crate. Supabase CLI candidato 3.6.0
requiere verificar sus comandos v3; no reutilizar instrucciones v2 a ciegas.

Fuentes: [Workers Free](https://developers.cloudflare.com/workers/platform/limits/),
[Hyperdrive Free](https://developers.cloudflare.com/hyperdrive/platform/pricing/),
[Supabase CLI](https://github.com/supabase/cli/releases/tag/v3.6.0).
