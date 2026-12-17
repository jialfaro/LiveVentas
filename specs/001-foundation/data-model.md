# Modelo propuesto — 001-foundation

Estado: recorte mínimo aplicado localmente en `supabase/migrations/202612160001_foundation.sql`; API de negocio pendiente de T004. Fuente: [dominio canónico](../../docs/architecture/domain.md). UUID y timestamptz, esquema privado liveventas_private. La migración aplicada es inmutable; evoluciones requieren otra migración.

Implementado: tenants con created_by y bootstrap_txid generado en servidor;
memberships OWNER/SELLER, ACTIVE/INACTIVE; plans; subscriptions mínima con plan_code,
status y created_at; audit_events con FK compuesta tenant/actor; onboarding_requests
con ámbito usuario/operación/clave y FK compuesta tenant/usuario. El bootstrap solo
visibiliza al creador en la transacción inicial; luego exige membresía activa.
Períodos de facturación, transiciones e idempotencia HTTP son ampliaciones de los
casos de uso correspondientes, no funcionalidades ya implementadas por este DDL.
SELECT de memberships solo permite filas propias para evitar recursión; el flujo
P2 deberá diseñar cuota/conteo bajo lock sin asumir que esa consulta ve otros miembros.
No ampliar permisos ni usar credenciales privilegiadas para eludir esa restricción.

## Entidades y relaciones mínimas

| Entidad | Datos y restricciones |
|---|---|
| tenants | `id` UUID PK; `name` no vacío tras trim; `slug` único; timezone `America/Lima` por defecto; TTL inicial 1440 minutos, positivo; `created_at` UTC. Propuesta técnica `created_by` UUID de identidad verificada para bootstrap/auditoría, no del body |
| memberships | PK `(tenant_id,user_id)`; tenant FK; user FK a identidad Auth global; `role IN (OWNER,SELLER)`; estado activo/inactivo. Toda relación tenant-owned futura referencia claves compuestas |
| plans | `code` global único; price_minor y capacidades enteras no negativas. Fixtures de FREE: precio 0, 20 variantes, 30 pedidos, 1 miembro. Catálogo de planes solo legible por runtime, no editable desde tenant |
| subscriptions | Una suscripción vigente por tenant en 001; tenant FK y plan global FK; FREE automático; estado y período. No compra, vencimiento automático, downgrade ni historial operador en esta fase |
| audit_events | UUID, tenant, actor verificado, tipo, target, request_id y UTC; metadata mínima sin tokens, credenciales ni PII. Inserción en la transacción de negocio |
| onboarding_requests | Soporte técnico de idempotencia antes de existir tenant: UNIQUE `(user_id,operation,key)`; hash canónico del body, tenant/result/status. RLS por usuario. Confirmar junto con alta, no en un commit separado |

`onboarding_requests` y `created_by` se proponen como soporte de requisitos existentes de atomicidad/idempotencia/bootstrap; no añaden funcionalidades de otra vertical. Su diseño definitivo debe superar las pruebas de RLS antes de ser aceptado.

Los límites exactos de longitud/formato de nombre y slug se fijarán en DTO/contrato y tests antes de implementar; no se atribuyen a la spec valores que no contiene. No aceptar campos desconocidos que pretendan fijar plan, rol, actor o tenant en el alta.

## Transacción de alta

1. Verificar identidad Auth en Worker; validar body y CSRF antes del caso de uso.
2. Abrir transacción Rust con rol runtime restringido. Establecer contexto verificado local; no copiar claims/headers sin verificación.
3. Reclamar clave de idempotencia por usuario/operación. Reintento con otro hash: 409; mismo hash: devolver resultado anterior autorizado. Serializar solicitudes concurrentes mediante unicidad y locks transaccionales.
4. Crear tenant, membresía OWNER activa y FREE; registrar auditoría y resultado idempotente.
5. Commit único. Cualquier error revierte todo. No publicar datos/resultados antes de commit.

## Policies y bootstrap que debe demostrar el spike

- Lectura de las propias membresías por identidad; listado de tiendas únicamente por membresías activas. No policy recursiva que consulte memberships aplicándose a sí misma.
- Bootstrap autorizado solo para el creador verificado de un tenant nuevo y su propia membresía OWNER; no añadir OWNER a tiendas ajenas ni convertir SELLER en OWNER. Probar rollback sin tenant huérfano y acceso a tenant del creador sin membresía activa.
- Las policies tenant-scoped comprueban pertenencia y estado en DB. SELECT usa visibilidad mínima; INSERT/UPDATE requieren `WITH CHECK` apropiado, no solo `USING`. Roles de migración y runtime separados; no recurrir a SECURITY DEFINER para resolver el bootstrap.
- Ausencia de contexto o contexto inválido falla cerrado. Probar que tras COMMIT/ROLLBACK/error la siguiente operación en la misma conexión no conserva identidad ni tenant anteriores.
- El contexto DB es una capacidad del Worker de confianza, no una defensa contra quien robe su credencial DB y establezca otro contexto. La credencial nunca llega a UI/CLI y los tests SQL se ejecutan con el rol runtime correcto.
- Grants de anon/authenticated/PUBLIC sobre tablas operativas revocados. Fuera de esquemas Data API expuestos. Test REST directo con usuarios A/B y sin sesión: ningún dato operativo accesible.

## P2 pendiente de decisión

Si se aprueba alta restringida: OWNER añade SELLER por UUID de usuario ya registrado; sin búsqueda de correos ajenos, envío de email ni API admin de Auth. El caso de uso valida existencia de identidad, bloquea capacidad del tenant, vuelve a leer plan/membresías activas y aplica cuota antes de insertar y auditar. Repetir no duplica; dos altas que compiten por el último cupo no lo superan. No permite rol OWNER desde payload.

FREE con OWNER consume su único miembro: rechazar alta adicional sin modificar el plan. Fixtures locales con PRO y usuarios sintéticos permiten probar SELLER. Cambiar FREE o posponer P2 requiere decisión explícita.

## Fuera de este modelo

No tablas de catálogo, inventario, pedidos, pagos, reservas ni operador. No migraciones anticipadas para 002–005. Los tipos de stock y dinero futuros mantienen las invariantes del dominio canónico.
