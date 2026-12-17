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
El cambio queda pendiente de una nueva ejecución Linux; el gate funcional local
y la decisión de continuar se distinguen de esta validación remota pendiente.

Archivos: supabase/config.jsonc, workflow CI, xtask/src/{local_stack,clean,main}.rs
y guías de arranque. Migraciones 1/2 conservan los hashes de session-t004.md.

## Nueva ejecución sobre la corrección

Corrección subida a main y 001-foundation en
[64eb8ce](https://github.com/jialfaro/LiveVentas/commit/64eb8cef86abc6d376f93fba0d6d4e043fda0b92).
Se inició un único workflow manual nuevo, respetando la autorización de CI gratuito:
[49981716978](https://github.com/jialfaro/LiveVentas/actions/runs/49981716978).

GitHub volvió a rechazar el arranque de native, wasm y postgres-local por bloqueo
de facturación de la cuenta. Los tres terminaron en 3 segundos sin ejecutar pasos;
sus anotaciones indican que el job no pudo iniciarse. Esta ejecución **no prueba
la corrección en Linux**, ni invalida los resultados locales o los jobs verdes del
intento anterior. No se modificaron planes, tarjetas, presupuestos ni proveedores.

| Run/commit | Native | Wasm | PostgreSQL |
|---|---|---|---|
| 49977716577 intento 3 / 2ae462a | success | success | fallo técnico en start; suites DB no ejecutadas |
| 49981716978 / 64eb8ce | bloqueado antes de pasos | bloqueado antes de pasos | bloqueado antes de pasos |

El 17-12-2026 el propietario indicó continuar mientras resuelve la facturación.
Se acepta el gate funcional local de 001 para desarrollar 002, con CI Linux
pendiente según [revisión actualizada](gate-review.md). No se marca CI aprobada
ni se autoriza piloto. Cuando GitHub permita nuevos jobs,
reanudar **49981716978** o ejecutar workflow_dispatch en main actualizado; no
repetir el commit 2ae462a, que conserva el arranque anterior. Revisar primero
start-local-stack y después todas las suites DB/HTTPS/E2E. No se reintenta mientras
persista el bloqueo administrativo ni se propone contratar infraestructura.
