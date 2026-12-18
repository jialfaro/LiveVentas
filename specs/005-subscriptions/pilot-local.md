# Simulacro local del piloto

## Repetir el ejercicio

Preparar Rust, Docker, certificados y ChromeDriver según el
[entorno local](../001-foundation/quickstart.md).
Con los puertos 54332, 54334, 54341, 8788 y 9515 libres, ejecutar desde la raíz.

```bash
cargo xtask verify-clean-foundation
```

La herramienta levanta un stack Supabase aislado en loopback. Aplica las
migraciones registradas, prueba PostgreSQL, Auth real, HTTPS y Chrome, ejecuta
el escenario de carga y restaura un respaldo lógico. Termina deteniendo solo
el stack generado y conserva sus volúmenes. El Supabase habitual mantiene sus
datos y configuración.

## Correo, acceso y exportación

- Mailpit entrega los códigos de confirmación de tres cuentas sintéticas.
  OWNER añade por UUID a la cuenta confirmada como SELLER, dentro de la cuota
  de PRO. La prueba comprueba que esa asignación conserva el conteo de mensajes.
- Un usuario ajeno recibe 404 al pedir el CSV de la tienda. Tras aplicar la
  revocación sintética en PostgreSQL, el SELLER mantiene una sesión Auth válida
  y pierde acceso al CSV. OWNER conserva acceso. La revocación de SELLER se
  simuló con una actualización controlada de la fixture de prueba.
- El CSV se comprueba página por página contra los UUID de venta y los
  cobros. Se verifica `Cache-Control: no-store` y el prefijo que neutraliza
  fórmulas en el alias sintético.
- Para un piloto externo queda pendiente elegir y aprobar el método de envío,
  verificar el remitente y probar entrega con destinatarios autorizados. El
  SMTP predeterminado de Supabase limita la entrega a direcciones previamente
  autorizadas y a dos mensajes por hora. [Supabase Auth SMTP](https://supabase.com/docs/guides/auth/auth-smtp).

## Recuperación del respaldo

El simulacro usa `pg_dump` en formato custom. Pasa el archivo sintético en
memoria a `pg_restore` y aplica una sola transacción en una base nueva del
mismo clúster PostgreSQL aislado. Compara el número de filas y las huellas de
contenido de las tablas de LiveVentas y de usuarios, identidades y factores
MFA de Auth. Comprueba RLS de las tiendas A/B y permisos del rol de operador
directamente en la base restaurada. [pg_dump 17](https://www.postgresql.org/docs/17/app-pgdump.html) · [pg_restore 17](https://www.postgresql.org/docs/17/app-pgrestore.html).

El ejercicio mide el tiempo para crear la base, restaurar y verificar el
contenido. La recuperación en otro clúster exige aprovisionar los roles
globales y sus credenciales por separado, recrear las conexiones de Auth y
del Worker y probar el inicio de sesión contra el destino. Los objetivos de
referencia del piloto siguen siendo RPO de 24 h y RTO de 4 h. Antes de operar
con datos reales queda pendiente verificar el respaldo cifrado, la retención
y una recuperación con esas condiciones. [Controles de infraestructura](../../docs/infrastructure.md).

## Controles de costos

Referencias publicadas para revisar antes de autorizar el piloto.

| Recurso | Límite publicado | Qué comparar |
| --- | --- | --- |
| Workers Free | 100 000 solicitudes al día, 10 ms de CPU por invocación y 128 MB de memoria. [Límites](https://developers.cloudflare.com/workers/platform/limits/) | Volumen de solicitudes y CPU por ruta en el runtime remoto. |
| Hyperdrive Free | 100 000 sentencias PostgreSQL al día. [Tarifas](https://developers.cloudflare.com/hyperdrive/platform/pricing/) | Sentencias por operación, incluyendo lecturas y escrituras. Mantener desactivada la caché para los datos privados. |
| Supabase Free | 500 MB de base de datos, 50 000 usuarios activos al mes y 5 GB de egress sin caché. [Plan Free](https://supabase.com/pricing) | Tamaño real y egress de la base y de Auth. El tamaño del CSV mide la salida HTTP al navegador. |
| GitHub Actions | Minutos y almacenamiento incluidos dependen del plan y del runner. [Facturación](https://docs.github.com/en/billing/concepts/product-billing/github-actions) | CI manual con límites de tiempo por job y despliegue fuera del workflow. Verificar presupuesto de cuenta antes de reactivar el CI. |

El presupuesto del ejercicio es USD 0. Para el piloto, los umbrales acordados
de revisión son 50 %, 70 % y 85 % de cada cuota. Para Workers y Hyperdrive
equivalen a 50 000, 70 000 y 85 000 al día, medidos por separado. En el
simulacro los conteos PostgreSQL provienen de `pg_stat_statements` y la latencia
incluye HTTPS local. La medición de CPU, memoria, latencia remota, límites de
cuenta y consumo facturable queda para una validación autorizada.

El repositorio usa el runner estándar de CI con activación manual y jobs
acotados a 40, 20 y 25 minutos. Wrangler prueba el Worker localmente con
telemetría y escritura de logs desactivadas. La variante local utiliza
Mailpit, confirmación de correo y límites por IP o identidad. La prueba de
abuso de Auth comprobó la respuesta 429.

## Resultados

`cargo xtask verify-clean-foundation` pasó en `liveventas-clean-85f62f1d`.
Incluyó 48 pruebas PostgreSQL, HTTPS, Chrome en escritorio y móvil,
la prueba de abuso y el simulacro.

| Medición | Resultado local |
| --- | --- |
| Carga | 52 mutaciones en 877 ms con cuatro clientes simultáneos, 32 ventas únicas, cuatro reintentos idempotentes y 16 cobros. |
| Latencia por mutación | p50 de 61 ms, p95 de 106 ms y máximo de 126 ms. Umbral del simulacro local de p95 ≤ 3 s. |
| Actividad PostgreSQL durante la carga | 1 212 llamadas atribuidas al rol comercial, incluidas sentencias de control. |
| Exportación | 32 filas, cuatro páginas y 4 340 bytes de CSV. El stock terminó en cero. |
| Respaldo lógico | 592 472 bytes en 127 ms. SHA-256 `4a24305292b2cb1a17b0d8a07bcf8e65dd3c81093aa4b69fc67e36edbb8f03c5`. |
| Recuperación verificada | 483 ms. Coincidieron las filas y el contenido de 34 tablas, incluidos 107 pedidos, 55 registros de pago, cuatro activaciones auditadas, 42 usuarios y tres factores MFA. |

`cargo xtask build-foundation` y `cargo xtask test-http` pasaron. La
compresión local con `gzip -n -9` midió 592 795 bytes de Wasm y 7 420 bytes
de JavaScript generado para el Worker. En el frontend midió 504 241 bytes de
Wasm, 8 505 de JavaScript generado y 2 143 de CSS. Son tamaños de archivos
comprimidos individualmente, medidos en el build de producción local.

`cargo xtask test-data-api` confirmó 30 tablas y una vista privadas.
Pasaron las pruebas de restricciones PostgreSQL, formato, Clippy de xtask
y de la prueba de carga, y las guardas de repositorio. CI remoto sigue pendiente.
