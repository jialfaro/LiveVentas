# Investigación y decisiones — 002

Fecha: 2026-12-17. Investigación del repositorio y de las pruebas existentes de
001; no se seleccionan versiones nuevas ni se atribuye una validación remota.

## Continuación y herramientas

Decisión: usar Spec Kit 1.2.2.dev0 instalado, integración generic y scripts oficiales
`setup-plan`/`setup-tasks`. Rust 1.100.1 y target wasm32 instalados se verifican en
esta sesión. Se conserva el gate funcional local 001 y se difiere CI remoto por
instrucción del propietario. Alternativa descartada: reintentar jobs bloqueados
o pagar infraestructura para desbloquear desarrollo local.

## Concurrencia y cuota

Decisión: usar advisory_xact_lock con namespace catalog-capacity y tenant UUID
como mutex por tienda para crear/activar/desactivar variantes. Tras bloquearlo
se releen estado/plan y COUNT de variantes activas bajo la misma transacción. FREE ya tiene
max_variants=20. Una desactivación libera capacidad; una reactivación la consume.
No añadir contador redundante mientras el índice tenant_id/active y ese mutex
permiten un conteo acotado. Futuras operaciones de plan deben tomar el mismo lock
antes de cambiar sus límites; no se implementa cambio de plan en 002. El rol
runtime no tiene UPDATE en subscriptions: FOR UPDATE sobre esa tabla requeriría
ampliar grants/policies. El advisory lock evita conceder escritura de planes.

Ajustes bloquean la fila de inventory con FOR UPDATE y revalidan OWNER activo;
el cálculo se realiza en Rust con checked_add. La mutación no toca reserved.
Alternativas descartadas: contar en UI o fuera de la transacción, sumar sin lock,
función SQL procedural y rol propietario/BYPASSRLS.

## Roles y catálogos

Decisión: OWNER crea producto/variantes, activa/desactiva y ajusta stock. Miembros
activos OWNER/SELLER consultan catálogo y movimientos de su tienda. Ambos pueden
registrar/consultar clientes para la venta; no editar ni borrar en este incremento.
Estas decisiones concretan roles de administración/venta sin agregar roles nuevos.
SKU: trim, ASCII mayúsculas, 1–64 bytes, solo A–Z/0–9/guion/punto/guion bajo.
SKU único por tienda incluso desactivado. Producto 1–120 caracteres; talla/color
1–40, trim y sin controles. Precio i64 >=0 en céntimos; no aritmética float.

## Ledger e idempotencia

Decisión: cada escritura lleva Idempotency-Key UUID y hash de solicitud normalizada
(tenant, actor, operación, ids y payload). Guardar proyección del resultado en
columnas tipadas, no entidades privilegiadas ni tokens: product_id, variant_id,
customer_id, movement_id y snapshots de campos de respuesta. Advisory lock por
clave primero; misma clave/payload recupera resultado original, distinto 409.
La pertenencia activa se comprueba también en reintentos; nunca sirve una respuesta
cacheada a un usuario revocado. Los tipos internos del adaptador no se comparten
con UI. Alternativa descartada: devolver el estado actual como resultado de un
ajuste anterior, que podría haber cambiado desde el primer intento.

## Clientes y fotos

Decisión: canal TIKTOK/INSTAGRAM/WHATSAPP/MANUAL y alias trim + lowercase Unicode,
1–80 caracteres sin controles; unicidad binaria sobre el alias ya normalizado,
sin eliminar acentos ni el prefijo @. Nombre/contacto opcionales, trim 1–120/1–80
si presentes, sin controles. Duplicado de alias/canal retorna 409; UI busca y permite
seleccionar/reutilizar el registro existente, sin sobrescribir contacto. No se
registran PII en logs. Datos de pruebas sintéticos. Fotos aplazadas según spec,
sin añadir bucket ni upload público/privado todavía.

## Compatibilidad

Decisión: reutilizar UUID, serde, sha2 y tokio-postgres del lockfile. El núcleo solo
usa std + UUID existente; validar nativo y Wasm. Toda orquestación y automatización
nueva será Rust; SQL únicamente declarativo/parametrizado. No hay incógnitas que
requieran cambiar ADR, hosting o gasto para este diseño.
