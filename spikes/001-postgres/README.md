# Spike PostgreSQL 001 — solo local

No es una API de negocio ni un servicio desplegable. Usa identidades sintéticas
fijas y responde únicamente comprobaciones técnicas. Nunca recibe identidad,
tenant o SQL del body/headers. Puerto 8790 loopback, Worker temporal del harness.
No importar este paquete en apps/api. El contrato público sigue en /v1.

Con el entorno Rust de .tools activado y Supabase local en ejecución:

```bash
cargo xtask prepare-postgres
cargo xtask test-postgres-probe
cargo xtask migrate-foundation
cargo test --locked -p liveventas-persistence --no-default-features --features native --test rls
cargo xtask test-rls-worker
cargo xtask test-data-api
cargo xtask test-db-constraints
```

Prepare genera una CA de desarrollo y certificado de servidor de 30 días en
.tools/postgres-tls (directorio 700, claves 600), los instala solo en el volumen
del PostgreSQL dedicado y activa ssl mediante recarga, sin reset. No instala CA
en el llavero del Mac ni desactiva validación de certificados. Las credenciales
aleatorias de probe/runtime quedan en ese directorio; jamás pegarlas en el chat.
Si el certificado expira, el setup falla: renovar explícitamente el certificado
local manteniendo validación, nunca desactivar TLS para obtener un resultado verde.

La migración 202612160001 se aplica una vez con transacción y ledger SHA256; un
hash distinto se rechaza. No editar ni borrar esa migración aplicada. Fixtures
SQL separadas, solo locales, con usuarios marcados liveventas_fixture y sin
correos, contraseñas de usuario, sesiones ni datos reales. Tenant A tiene fixture
PRO con capacidad para OWNER/SELLER; FREE no se modifica para añadir miembros.

## Transporte comprobado

El conector Worker estricto exige STARTTLS y comprueba pg_stat_ssl. En el binding
local de Wrangler 4.174.0, su proxy oficial termina TLS hacia PostgreSQL: la URI
se fija a sslmode=verify-full y la CA se confía solo en ese proceso mediante
NODE_EXTRA_CA_CERTS. Ese tramo está cifrado y valida certificado/hostname; el
tramo interno Worker→proxy de loopback no es TLS y no se presenta como tal.

El conector connect_local_binding con NoTls está detrás de la feature
local-probe, no habilitada por worker normal; no es configuración de producción.
Siempre comprueba SSL real en el backend. Los controles negativos sin CA fallan
tanto en directo como por binding; con CA pasan. El conector nativo Rustls
también rechaza hostname incorrecto. No hay fallback a texto plano hacia la DB.

No se ha creado ni probado un Hyperdrive remoto. El binding local no reproduce
pool/caché del servicio: solo se prueba limpieza A/B sobre una conexión reutilizada
con PID comprobado. Pool remoto, TLS de ese recorrido y caché desactivada requieren
validación autorizada antes del piloto; estos resultados no la sustituyen.

## Límites de las pruebas de identidad

La suite SQL usa UUID sintéticos fijados por el harness, no validación de sesión.
El helper de Data API firma JWT authenticated de dos minutos para las fixtures
con el secreto **local**, confirma que Auth reconoce A/B y comprueba que seis
tablas privadas no se exponen ni aparecen en public. Claves/JWT solo en memoria
y stdin de curl; WRANGLER_WRITE_LOGS=false en Workers de prueba. No se usa un
service_role en la aplicación ni se desactiva confirmación de correo.

El BFF de T004 deberá validar Auth y pertenencia antes de begin_identity. No se
afirma que login, refresh, cookies, CSRF o logout estén implementados/probados.
