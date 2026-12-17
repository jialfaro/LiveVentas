# Entorno Supabase local — 001

CLI fijado: 3.6.0. `supabase init` genera config.jsonc en esta versión; no se
mantiene un config.toml paralelo. Proyecto local `liveventas-foundation-local`,
PostgreSQL 17, Auth REST y bandeja de correo de pruebas. Migración privada
202612160001 y ampliación 202612160002 aplicadas/verificadas localmente; fixtures sintéticas separadas en
spikes/001-postgres. Storage, Realtime, Studio, Edge Runtime y Analytics
desactivados; no se requiere ninguna clave externa ni cuenta cloud.

T004 usa correo de confirmación por código en supabase/templates/confirmation.html;
solo Mailpit local, sin SMTP externo. Auth/UI requieren HTTPS en 8788. Una instalación
anterior debe reiniciar solo este stack, conservando backup/volúmenes, para activar
la plantilla. [Comandos Auth y arranque vacío](../specs/001-foundation/quickstart.md).

Desde la raíz de LiveVentas con Docker Desktop disponible:

```bash
.tools/bin/supabase config validate
cargo xtask start-local-stack
cargo xtask check-local-stack
```

El arranque puede descargar imágenes oficiales y consumir disco/memoria local.
La aplicación automática de migraciones de la CLI está desactivada: ejecutar
`cargo xtask migrate-foundation` después de preparar TLS. Rust aplica el DDL y
conserva el ledger SHA256; no editar SQL aplicado. El wrapper de arranque evita
imprimir claves y produce diagnóstico por categorías sin stderr privado.
No usar `--ignore-health-check`: un servicio no saludable es una prueba fallida.
La configuración no está vinculada a cloud. No ejecutar login, link, db push,
reset, init --force ni el stack experimental como parte de este setup.

Puertos previstos: API/Auth 54321, PostgreSQL 54322, bandeja local 54324.
Los tres puertos están verificados en 127.0.0.1 tras el reinicio en una red
dedicada. `check-local-stack` falla ante bindings públicos, ausentes o adicionales,
servicios DB/gateway/correo no saludables o PostgreSQL sin aceptar conexiones.
Ese diagnóstico básico no prueba RLS/Auth/TLS ni accesibilidad desde otra máquina.
T003 añade suites nativas/Worker/TLS/Data API verificadas en el [spike](../spikes/001-postgres/README.md).
Usar únicamente datos sintéticos. No pegar claves, tokens ni URLs DB con
credenciales que pueda mostrar la salida de start/status. Compartir solo estado
de salud o errores redactados. Revisar los bindings de puertos efectivos antes
de usar credenciales locales; nunca publicar estos servicios por un túnel.

Data API solo incluye public y exige grants explícitos para tablas nuevas. El
esquema operativo privado, rol runtime no propietario/sin BYPASSRLS y pruebas
directas/Worker ya se implementaron en T003. Esto no acredita Auth BFF ni cookies
Secure; HTTP de Auth local tampoco acredita HTTPS de la aplicación.
Mantener confirmación de email con la bandeja local; no enviar emails externos.

## Red local reproducible

La red `liveventas-foundation-loopback` ya existe en este Mac. Para un Mac nuevo,
crear una sola vez antes de arrancar Supabase:

```bash
docker network create --driver bridge --opt com.docker.network.bridge.host_binding_ipv4=127.0.0.1 --label liveventas.scope=001-foundation liveventas-foundation-loopback
```

Si ya existe, verificarla en vez de recrearla:

```bash
docker network inspect liveventas-foundation-loopback --format '{{.Driver}}|{{index .Options "com.docker.network.bridge.host_binding_ipv4"}}'
```

Esperado: bridge|127.0.0.1. Usar siempre start con el network-id anterior. Si un
stack existente publica en 0.0.0.0, corregir con un reinicio local que conserva
volúmenes:

```bash
.tools/bin/supabase stop --project-id liveventas-foundation-local
.tools/bin/supabase start --network-id liveventas-foundation-loopback
cargo xtask check-local-stack
```

No usar stop --no-backup ni --all; no resetear ni eliminar volúmenes. Este ajuste
solo afecta la red del proyecto, no la configuración global de Docker.
Fuentes: [bindings de redes bridge Docker](https://docs.docker.com/engine/network/drivers/bridge/)
y [network-id de Supabase CLI](https://supabase.com/docs/reference/cli/supabase-start).
