# Validación Linux — 001

Actualización: 2026-12-17 UTC. Mantener Rust Full Stack, CI manual en runners
estándar del repositorio público y ningún despliegue/servicio de pago.

## Primer intento con ejecución real

El propietario confirmó que el action volvió a ejecutarse. Run
[49977716577, intento 3](https://github.com/jialfaro/LiveVentas/actions/runs/49977716577/attempts/3),
commit 2ae462aacb09066d39fe6ac364f364641e13c603. El bloqueo administrativo previo
ya no impidió iniciar jobs. Native terminó success: fmt, guardas, Clippy, tests,
OpenAPI y audit. Postgres-local falló al ejecutar supabase start; su stdout/stderr
estaban redirigidos a /dev/null, de modo que ese log no permite atribuir SQLSTATE
ni mensaje específico. Las suites DB no llegaron a ejecutarse en ese intento.
Wasm terminó success: builds/checks/Clippy Rust-Wasm, routing/assets HTTP y
componentes reales en Chrome Linux pasaron. Resultado del intento: native y wasm
success, postgres-local failure durante start, antes de sus suites DB.

## Reproducción y corrección del primer arranque

Se reforzó verify-clean-foundation para copiar **ambos archivos de migración**
al directorio Supabase del proyecto aislado antes de start. Con la configuración
anterior (migrations.enabled=true), el arranque falló localmente en la etapa de
migraciones. No se imprimió salida privada. La prueba limpia anterior solo copiaba
config/plantilla y leía el DDL desde Rust después de start: no cubría la aplicación
automática de SQL de un checkout completo.

El ejecutor canónico ya era cargo xtask migrate-foundation: transacción Rust,
roles mínimos y ledger SHA256. Se fija db.migrations.enabled=false para que la
CLI arranque el stack y no ejecute el DDL propio antes del bootstrap controlado.
Las migraciones no se omiten: el comando Rust sigue aplicándolas y comprobando
sus hashes. No cambió ningún archivo SQL aplicado, policy, grant ni el hosting.
La CLI documenta el primer arranque y las migraciones en el
[flujo local](https://supabase.com/docs/guides/local-development/cli-workflows).

Nuevo start-local-stack captura salida de la CLI y solo publica categorías
conocidas de error (migraciones, SQLSTATE, salud, descarga, disco, puerto, timeout),
nunca stderr arbitrario ni variables de conexión. CI usa ese comando Rust.
Un test mezcla mensaje de error con una credencial sintética y comprueba que
el diagnóstico conserva la categoría sin exponer la credencial.

## Evidencia local de la corrección

| Comando/caso | Resultado |
|---|---|
| cargo test --locked -p xtask | 0; cuatro tests, incluida redacción de diagnóstico |
| cargo clippy --locked -p xtask -- -D warnings | 0 |
| supabase config validate | 0; válida/completa, sin warnings ni errores |
| verify-clean-foundation antes del cambio de config, con SQL presente | 1 esperado; fallo durante migraciones de arranque, stack aislado detenido |
| verify-clean-foundation tras el cambio, SQL presente | 0; stack liveventas-clean-1fb2efee real y vacío, cero esquema/roles propios antes del ejecutor Rust |
| Suites dentro del stack nuevo | 0; RLS/TLS, rollback/cupo concurrente, Auth, API, E2E con latencia y abuso |

El stack nuevo quedó detenido con sus volúmenes conservados; se restauró la
configuración dev del habitual. Sin reset/no-backup ni alteración de datos reales.
El cambio queda pendiente de una nueva ejecución Linux antes de cerrar gate 001.

Archivos: supabase/config.jsonc, workflow CI, xtask/src/{local_stack,clean,main}.rs
y guías de arranque. Migraciones 1/2 conservan los hashes de session-t004.md.
