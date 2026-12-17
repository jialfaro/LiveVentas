# PoC técnico 001

Alcance autorizado: preparar y compilar Leptos CSR, Router y workers-rs; verificar
que la superficie tokio-postgres/Socket se puede compilar. No es la aplicación.

**Estado actual: ambos PoC compilan en release.** Pasan fmt/check/clippy por target
y el build Worker desde raíz y desde su paquete. Cargo.lock ya existe y se exige
`--locked`. Wrangler completa el custom build; la comprobación HTTP en esta sesión
sigue pendiente porque el entorno deniega abrir el puerto local (`listen EPERM`).

Desde la raíz, tras instalar herramientas según
[entorno de desarrollo](../../docs/development-environment.md):

```bash
cargo xtask check-spikes
cargo xtask build-spikes
tooling/wrangler/node_modules/.bin/wrangler dev --local --config spikes/001-compatibility/worker/wrangler.toml
```

Para reconstruir solo el Worker, ejecutar `cargo xtask build-worker`. Wrangler usa
ese comando para fijar el crate y el directorio de build. No ejecutar
`worker-build --release` directamente en la raíz: es un workspace virtual, sin
`[package]`, y worker-build intentaría leer el manifiesto equivocado.

`/` y `/prueba` muestran la prueba CSR. `/v1/health` devuelve un estado técnico
JSON. Las demás rutas API devuelven 404 JSON; no existen login ni onboarding.
La función de prueba PostgreSQL no se expone por HTTP y no se ejecuta al iniciar.
Compilarla no prueba una conexión, rollback real, TLS, RLS ni Hyperdrive remoto.

Los artefactos JS los generan Trunk/worker-build; no se mantienen como código propio.
No ejecutar deploy, login cloud, crear Hyperdrive ni proporcionar credenciales reales.
