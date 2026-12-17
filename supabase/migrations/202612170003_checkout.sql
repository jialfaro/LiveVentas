-- Checkout: la transacción y la validación de negocio residen en Rust.
SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.orders (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    customer_id uuid NOT NULL,
    live_session_id uuid,
    channel text NOT NULL,
    kind text NOT NULL DEFAULT 'SALE' CHECK(kind='SALE'),
    commercial_status text NOT NULL DEFAULT 'CONFIRMED' CHECK(commercial_status='CONFIRMED'),
    fulfillment_status text NOT NULL DEFAULT 'PENDING' CHECK(fulfillment_status IN ('PENDING','PREPARING','SHIPPED','DELIVERED')),
    currency text NOT NULL DEFAULT 'PEN' CHECK(currency='PEN'),
    total_minor bigint NOT NULL CHECK(total_minor>=0),
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Evita reutilizar una orden confirmada para autorizar otro descuento.
    created_txid bigint NOT NULL DEFAULT txid_current(),
    UNIQUE(tenant_id,id),
    FOREIGN KEY(tenant_id,customer_id) REFERENCES liveventas_private.customers(tenant_id,id),
    FOREIGN KEY(tenant_id,live_session_id) REFERENCES liveventas_private.live_sessions(tenant_id,id),
    FOREIGN KEY(tenant_id,created_by) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    CHECK((live_session_id IS NULL AND channel='MANUAL') OR
          (live_session_id IS NOT NULL AND channel IN ('TIKTOK','INSTAGRAM','WHATSAPP')))
);
CREATE INDEX orders_created ON liveventas_private.orders(tenant_id,created_at,id);

CREATE TABLE liveventas_private.order_items (
    tenant_id uuid NOT NULL,
    order_id uuid NOT NULL,
    variant_id uuid NOT NULL,
    qty bigint NOT NULL CHECK(qty>0),
    unit_price_minor bigint NOT NULL CHECK(unit_price_minor>=0),
    sku_snapshot text NOT NULL CHECK(octet_length(sku_snapshot) BETWEEN 1 AND 64),
    name_snapshot text NOT NULL CHECK(length(name_snapshot) BETWEEN 1 AND 120),
    stock_after bigint NOT NULL,
    reserved_snapshot bigint NOT NULL,
    PRIMARY KEY(tenant_id,order_id,variant_id),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id),
    FOREIGN KEY(tenant_id,variant_id) REFERENCES liveventas_private.variants(tenant_id,id),
    CHECK(reserved_snapshot>=0 AND stock_after>=reserved_snapshot)
);

CREATE TABLE liveventas_private.order_usage (
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    month_start date NOT NULL CHECK(extract(day FROM month_start)=1),
    used integer NOT NULL CHECK(used>0),
    PRIMARY KEY(tenant_id,month_start)
);

CREATE TABLE liveventas_private.sale_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    operation text NOT NULL CHECK(operation='CONFIRM_SALE'),
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK(request_hash COLLATE "C" ~ '^[0-9a-f]{64}$'),
    order_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,actor_id,operation,key),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id)
);

ALTER TABLE liveventas_private.stock_movements ADD COLUMN order_id uuid;
ALTER TABLE liveventas_private.stock_movements
    ADD FOREIGN KEY(tenant_id,order_id,variant_id)
    REFERENCES liveventas_private.order_items(tenant_id,order_id,variant_id);
CREATE UNIQUE INDEX movements_once_per_sale_line
    ON liveventas_private.stock_movements(tenant_id,order_id,variant_id)
    WHERE order_id IS NOT NULL;

ALTER TABLE liveventas_private.orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.orders FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_items FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_usage ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_usage FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.sale_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.sale_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY orders_read ON liveventas_private.orders FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
    AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY orders_create ON liveventas_private.orders FOR INSERT TO liveventas_runtime
WITH CHECK(created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND created_txid=txid_current() AND fulfillment_status='PENDING'
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=orders.created_by AND m.status='ACTIVE')
    AND (live_session_id IS NULL OR EXISTS(SELECT 1 FROM liveventas_private.live_sessions l
        WHERE l.tenant_id=orders.tenant_id AND l.id=orders.live_session_id
          AND l.closed_at IS NULL AND l.channel=orders.channel)));

CREATE POLICY order_items_read ON liveventas_private.order_items FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=order_items.tenant_id
    AND o.id=order_items.order_id));
CREATE POLICY order_items_create ON liveventas_private.order_items FOR INSERT TO liveventas_runtime
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=order_items.tenant_id
    AND o.id=order_items.order_id AND o.created_txid=txid_current()
    AND o.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND o.id=nullif(current_setting('liveventas.sale_order',true),'')::uuid));

CREATE POLICY order_usage_read ON liveventas_private.order_usage FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=order_usage.tenant_id
    AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY order_usage_create ON liveventas_private.order_usage FOR INSERT TO liveventas_runtime
WITH CHECK(used=1 AND month_start=date_trunc('month',now() AT TIME ZONE 'America/Lima')::date
    AND EXISTS(SELECT 1 FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code
       WHERE s.tenant_id=order_usage.tenant_id AND s.status='ACTIVE' AND p.max_orders>=1));
CREATE POLICY order_usage_update ON liveventas_private.order_usage FOR UPDATE TO liveventas_runtime
USING(month_start=date_trunc('month',now() AT TIME ZONE 'America/Lima')::date
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=order_usage.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code
    WHERE s.tenant_id=order_usage.tenant_id AND s.status='ACTIVE' AND order_usage.used<=p.max_orders));

CREATE POLICY sale_requests_read ON liveventas_private.sale_requests FOR SELECT TO liveventas_runtime
USING(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=sale_requests.tenant_id AND o.id=sale_requests.order_id));
CREATE POLICY sale_requests_create ON liveventas_private.sale_requests FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=sale_requests.tenant_id
        AND o.id=sale_requests.order_id AND o.created_by=sale_requests.actor_id
        AND o.created_txid=txid_current()));

-- El escritor de ajustes manuales sigue limitado a OWNER y queda separado de checkout.
ALTER POLICY inventory_update ON liveventas_private.inventory
USING(nullif(current_setting('liveventas.sale_order',true),'') IS NULL
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'))
WITH CHECK(nullif(current_setting('liveventas.sale_order',true),'') IS NULL
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));

-- Se permite tomar el lock antes de congelar la línea. Para escribir se exige
-- el saldo registrado en la línea del pedido nuevo de ese mismo actor y tienda.
CREATE POLICY inventory_sale ON liveventas_private.inventory FOR UPDATE TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=inventory.tenant_id
    AND o.id=nullif(current_setting('liveventas.sale_order',true),'')::uuid
    AND o.created_txid=txid_current() AND o.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.orders o JOIN liveventas_private.order_items x
    ON x.tenant_id=o.tenant_id AND x.order_id=o.id
    WHERE o.tenant_id=inventory.tenant_id AND o.id=nullif(current_setting('liveventas.sale_order',true),'')::uuid
      AND o.created_txid=txid_current() AND o.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
      AND x.variant_id=inventory.variant_id AND x.stock_after=inventory.on_hand AND x.reserved_snapshot=inventory.reserved));

ALTER POLICY movements_create ON liveventas_private.stock_movements
WITH CHECK(order_id IS NULL AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=stock_movements.tenant_id
        AND m.user_id=stock_movements.actor_id AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY movements_sale ON liveventas_private.stock_movements FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.sale_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o JOIN liveventas_private.order_items x
        ON x.tenant_id=o.tenant_id AND x.order_id=o.id
        WHERE o.tenant_id=stock_movements.tenant_id AND o.id=stock_movements.order_id
          AND o.created_txid=txid_current() AND o.created_by=stock_movements.actor_id
          AND x.variant_id=stock_movements.variant_id AND -x.qty=stock_movements.delta_on_hand
          AND x.stock_after=stock_movements.resulting_on_hand AND x.reserved_snapshot=stock_movements.resulting_reserved));

REVOKE ALL ON liveventas_private.orders,liveventas_private.order_items,liveventas_private.order_usage,liveventas_private.sale_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.orders,liveventas_private.order_items,liveventas_private.order_usage,liveventas_private.sale_requests TO liveventas_runtime;
GRANT INSERT(id,tenant_id,customer_id,live_session_id,channel,total_minor,created_by) ON liveventas_private.orders TO liveventas_runtime;
GRANT INSERT(tenant_id,order_id,variant_id,qty,unit_price_minor,sku_snapshot,name_snapshot,stock_after,reserved_snapshot) ON liveventas_private.order_items TO liveventas_runtime;
GRANT INSERT(tenant_id,month_start,used), UPDATE(used) ON liveventas_private.order_usage TO liveventas_runtime;
GRANT INSERT(tenant_id,actor_id,operation,key,request_hash,order_id) ON liveventas_private.sale_requests TO liveventas_runtime;
GRANT INSERT(order_id) ON liveventas_private.stock_movements TO liveventas_runtime;
RESET ROLE;
