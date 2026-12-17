# Revisión del gate 001

Fecha: 2026-12-16. Entrega funcional base: 7cda272. Alcance: fundamentos 001,
Rust Full Stack y desarrollo local. Esta revisión no autoriza piloto ni despliegue.

**Actualización 17-12-2026: gate funcional local aceptado para continuar con 002;
CI Linux completa pendiente.**

El propietario indicó: «el CI no ejecuta por el momento por un tema de dinero
que mañana se estará actualizando continuemos». Se continúa el desarrollo local
con la evidencia ejecutada de A/B, login y creación de tienda que exige el gate
de `spec.md`. La condición adicional de esperar Linux en esta revisión queda
diferida por esa instrucción. No se modifica la constitución, el requisito de CI,
los ADR, la especificación ni el gate previo a piloto. No es aprobación de CI ni
permiso de despliegue. No se reintenta Actions hasta que confirme el desbloqueo.

Main contiene la entrega con autorización explícita. El intento 3 sí ejecuta jobs:
native y wasm pasaron, y postgres-local detectó un fallo de primer arranque. La
corrección 64eb8ce pasa la prueba limpia local, pero GitHub bloqueó el nuevo run
49981716978 antes de ejecutar pasos. [Evidencia Linux](ci-linux.md): queda pendiente
validar PostgreSQL en el commit corregido. No se reintenta el commit anterior.
Los apartados siguientes conservan el registro de la integración y bloqueo inicial.
Hasta esa revisión no se había iniciado 002. La continuación local de 002 se
registra en su propio plan; no se modificó la facturación.

## Evidencia local

| Criterio del plan | Evidencia | Estado |
|---|---|---|
| Constitución, ADR y P2 | Constitución 4e49e41130534de557e6ef66521e7407163ef60b; ADR sin cambios; P2 aprobado por el propietario | Conforme |
| Targets y UI | Builds UI/Worker, componentes Wasm y E2E escritorio/390 px en sesión T004 | Conforme local |
| Routing mismo origen | Catorce casos HTTP, errores API JSON y assets; recarga directa | Conforme local |
| Auth y sesión | Supabase Auth real, HTTPS, flags de cookies, CSRF, falso/expirado con control positivo, rotación/refresh concurrente y logout | Conforme local |
| Alta atómica | Onboarding concurrente/idempotente y fallo intermedio sin efectos parciales | Conforme local |
| Aislamiento | API A/B e inactivos; RLS SQL/Worker, grants/FK y ocho tablas fuera de Data API | Conforme local |
| Roles y cuota | OWNER añade SELLER; FREE rechaza segundo miembro; dos altas por último cupo dejan una | Conforme local |
| Contrato y errores | OpenAPI Rust, referencias/operationId y DTO estrictos sobre respuestas reales | Conforme local |
| Reproducibilidad | Segundo stack vacío real, migraciones inmutables y suites repetidas sin reset del habitual | Conforme local |
| Límites y evidencias | session-t001-t002.md, session-t003.md y session-t004.md; Hyperdrive remoto reservado a piloto autorizado | Documentados |

La revisión añade captura de errores de runtime del navegador y navegación con
800 ms de latencia mientras hay solicitudes Auth pendientes. Auth/tenancy/E2E/
abuso pasan; cero errores panic/runtime/disposed detectados en los perfiles de prueba.
No se añaden mocks ni código aplicativo de otro lenguaje. Formato, Clippy del
harness y guardas del repositorio pasan. No se repiten suites ajenas a estos cambios.

## Integración Git y CI

GitHub confirmó que main (097b16b) y foundation (7cda272) carecían de ancestro
común. Se comprobó que ambos son el mismo proyecto y conservan constitución,
ADR, PRD, arquitectura y spec 001 idénticos. La unión se preparó en worktree
aislado; seis conflictos de archivos añadidos se resolvieron conservando el
contenido verificado de T004. El commit 41c4a9f tiene **cero diferencias de árbol**
respecto a 7cda272 y preserva ambas historias; no hubo rebase ni force push.

La consulta de Actions encontró cero workflows registrados y cero runs/statuses
para 7cda272. El workflow manual solo estaba en foundation. GitHub requiere el
archivo en la rama predeterminada para registrar workflow_dispatch:
[ejecución manual](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow).
Se prepara integración por avance directo en el mismo remoto autorizado, seguida
de CI manual. Main no tiene protección configurada; no se desactivó ninguna regla.

Presupuesto: repositorio público confirmado por API; runners estándar ubuntu-24.04,
sin runners grandes, caches, uploads de artefactos, proveedores cloud ni deploy.
GitHub documenta esos runners como gratuitos para repos públicos:
[facturación de Actions](https://docs.github.com/en/billing/concepts/product-billing/github-actions).

## Resultado remoto y autorización

La revisión automática rechazó el primer intento de actualizar main, porque el
permiso previo de push a 001-foundation no incluía cambiar la rama pública
predeterminada. El comando rechazado no se ejecutó. Se subió solo la rama ya
autorizada y se presentó la comparación revisable con ancestro común.

El propietario respondió explícitamente «Autorizar integración en main y CI
gratuito». Después se ejecutó avance directo 097b16b → 2ae462a en main y un único
workflow_dispatch sobre main. No force push, cambio de remoto, despliegue ni
aprovisionamiento Cloudflare/Supabase. El árbol validado se conserva.

Run real: [49977716577](https://github.com/jialfaro/LiveVentas/actions/runs/49977716577),
commit 2ae462aacb09066d39fe6ac364f364641e13c603. Sus jobs native, postgres-local y
wasm figuran como failure, **sin pasos ejecutados**. Los tres muestran el mismo
motivo: cuenta bloqueada por una incidencia de facturación. Es un bloqueo previo
a la asignación/ejecución del job, no un resultado de compilación o tests.

Se consultaron jobs, steps y anotaciones: steps=[] en los tres. No se descargaron
logs privados ni se modificaron planes, tarjetas o presupuestos. No se reintentará
CI hasta que el propietario confirme el desbloqueo. La autorización de CI gratuito
persiste; no incluye resolver cobros o contratar servicios.

**CI Linux no validada.** La exigencia de esperar CI antes de 002 que se registró
inicialmente queda diferida según la actualización del propietario al inicio de
este documento. No se declara verde por resultados del Mac. Tras resolver el
bloqueo, ejecutar una vez `gh workflow run ci.yml --repo jialfaro/LiveVentas --ref main`,
inspeccionar los tres jobs y corregir cualquier fallo técnico que entonces aparezca.

## Fuera del gate local

Hyperdrive remoto (pool/caché/TLS), CPU/cuotas reales del Worker, restore de
producción y configuración de correo externo requieren el gate previo a piloto
y autorización separada. No se crean recursos Cloudflare/Supabase cloud.
Continúan las advertencias de mantenimiento chrono/paste documentadas por T004;
no se ignoran vulnerabilidades ni se afirma revocación instantánea de access JWT.
