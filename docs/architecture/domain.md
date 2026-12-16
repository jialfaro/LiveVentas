# Dominios y modelo de negocio
| Módulo | Responsabilidad | Entidades |
|---|---|---|
| Identity & Tenancy | Membresía, roles, tienda | tenants, memberships |
| Catalog | Producto y variantes | products, variants |
| Inventory | Stock y movimientos | inventory, stock_movements |
| Customers | Compradores y alias | customers |
| Live Sales | Contexto de la transmisión | live_sessions |
| Commerce | Pedidos y reservas | orders, order_items |
| Payments | Registro y devoluciones | payment_entries |
| Fulfillment | Preparación/entrega | order_status_history |
| Billing | Suscripción del comercio y uso | plans, subscriptions, usage_counters |
| Audit | Trazabilidad | audit_events, idempotency_records |
## Límites de contexto
Los módulos operan dentro de un backend; no son microservicios. Comercio coordina inventario y pagos en una sola transacción cuando modifican invariantes. Billing restringe capacidad de nuevas operaciones, no impide consultar/exportar datos existentes. Los servicios futuros solo acceden por contratos autorizados.
## Modelo relacional lógico
UUID para ids, tenant_id obligatorio para datos tenant-owned. Timestamps timestamptz. Unicidad SKU por tienda; claves foráneas compuestas (tenant_id, id) en relaciones para bloquear referencias cruzadas incluso con RLS. auth.users y plans son globales; operator_memberships(user_id,role,status) global, sin grants de escritura desde tienda y con auditoría de elevación/revocación; membership (tenant_id,user_id) único, rol y estado. Cada usuario puede pertenecer a varias tiendas.
- tenants(id, name, slug, timezone, reservation_ttl_minutes, created_at); memberships(tenant_id,user_id,role,status).
- products(id,tenant_id,name,description,status,photo_path); variants(id,tenant_id,product_id,sku,size,color,price_minor,active).
- inventory(tenant_id,variant_id,on_hand,reserved); stock_movements(id,tenant_id,variant_id,order_id?,delta_on_hand,delta_reserved,reason,actor_id,created_at). CHECK on_hand >= 0 AND reserved >= 0 AND reserved <= on_hand.
- customers(id,tenant_id,name,channel,handle,contact?), unique alias/channel where present; live_sessions(id,tenant_id,channel,label,started_at,closed_at).
- orders(id,tenant_id,customer_id?,live_session_id?,channel,kind,commercial_status,fulfillment_status,currency,total_minor,expires_at?,created_by,created_at); order_items(id,tenant_id,order_id,variant_id,qty,unit_price_minor,sku_snapshot,name_snapshot).
- payment_entries(id,tenant_id,order_id,kind [RECEIPT,REFUND], method,amount_minor,reference?,created_by,created_at); no edits destructive; correcciones con entradas compensatorias autorizadas. net_paid = receipts − refunds; balance = max(total − net_paid,0). No sobrepago sin futura política.
- subscriptions(tenant_id,plan_id,status,current_period_start,current_period_end); plans(code,price_minor,max_variants,max_orders,max_members); usage_counters(tenant_id,period_start,metric,value).
- audit_events(id,tenant_id,actor_id,event_type,target_id,request_id,created_at,redacted_metadata); idempotency_records(tenant_id,user_id,operation,key,request_hash,response_code,result_id,created_at).
## Reserva y ventas
- Crear reserva: commercial_status=HELD, expires_at calculado servidor, on_hand intacto; reserved += qty. Si no hay stock disponible, 409. Total congelado del pedido.
- Vender sin reserva: CONFIRMED, on_hand -= qty. El pago se puede registrar después; el MVP exige saldo cero para pasar a preparación/entrega. No se implementa crédito ni cuentas por cobrar posteriores a entrega.
- Una reserva sigue HELD hasta confirmación/cancelación/vencimiento aunque haya pago completo. Confirmar (solo con pago completo en MVP): reserved -= qty y on_hand -= qty; transición CONFIRMED. fulfillment se inicia PENDING.
- Al vencer sin dinero neto registrado: EXPIRED; liberar reserved una sola vez. Con adelanto neto >0 y saldo >0: REVIEW_REQUIRED, mantiene stock hasta resolución del OWNER. Si pagado totalmente: no liberar por vencimiento; marcar revisión si no se confirma. Revisar vencimientos al consultar desde un caso de uso Rust con transacción y, antes de comprobar stock para una venta/reserva, hacer la reconciliación de reservas relevantes en transacción con locks de orden estable. Tarea periódica opcional como optimización; no depender de cron.
- Cancelar reserva con net_paid=0: CANCELLED y libera stock. Con adelanto debe resolver OWNER: registrar devolución efectivamente realizada por fuera, conservar evidencia de registro y liberar stock solo cuando net_paid=0. Sin devolución confirmada permanece REVIEW_REQUIRED. No automatizar transferencias. La política de retención no se implementa en MVP.
- Venta confirmada no vuelve a reserva; reversión de venta/returns queda fuera del MVP, requiere procedimiento manual documentado. No permitir borrar venta o pago.
- Fulfillment: PENDING → PREPARING → SHIPPED → DELIVERED, únicamente CONFIRMED y net_paid=total. Entrega directa puede pasar PREPARING→DELIVERED.
## Consistencia
Mutaciones críticas dentro de una transacción PostgreSQL controlada por caso de uso Rust (evaluar tokio-postgres/Hyperdrive en 001), SQL parametrizado, constraints y RLS con rol mínimo y contexto local validado por solicitud. No usar procedimientos de negocio ni funciones privilegiadas sin decisión aprobada. Bloquear filas de órdenes y contadores y variantes ordenadas por UUID; la reserva, movimiento, auditoría, cuota e idempotencia se confirman juntos. UNIQUE de idempotencia; misma clave y mismo payload devuelve resultado previo; payload distinto devuelve 409. No consultar datos de otro tenant ni siquiera en errores. No confiar en precio, rol o saldo enviados por UI.
