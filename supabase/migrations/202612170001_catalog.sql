-- Catálogo 002: DDL/RLS declarativos. Transacciones y reglas multi-fila en Rust.
SET LOCAL ROLE liveventas_migrator;
CREATE TABLE liveventas_private.products (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    name text NOT NULL CHECK (name=btrim(name) AND length(name) BETWEEN 1 AND 120 AND name !~ '[[:cntrl:]]'),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(tenant_id,id)
);
CREATE TABLE liveventas_private.variants (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    product_id uuid NOT NULL,
    sku text NOT NULL CHECK (octet_length(sku) BETWEEN 1 AND 64 AND sku COLLATE "C" ~ '^[A-Z0-9._-]+$'),
    size text NOT NULL CHECK (size=btrim(size) AND length(size) BETWEEN 1 AND 40 AND size !~ '[[:cntrl:]]'),
    color text NOT NULL CHECK (color=btrim(color) AND length(color) BETWEEN 1 AND 40 AND color !~ '[[:cntrl:]]'),
    price_minor bigint NOT NULL CHECK (price_minor>=0),
    active boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(tenant_id,id),
    UNIQUE(tenant_id,sku),
    FOREIGN KEY(tenant_id,product_id) REFERENCES liveventas_private.products(tenant_id,id)
);
CREATE INDEX variants_active ON liveventas_private.variants(tenant_id,active,id);
CREATE TABLE liveventas_private.inventory (
    tenant_id uuid NOT NULL,
    variant_id uuid NOT NULL,
    on_hand bigint NOT NULL DEFAULT 0,
    reserved bigint NOT NULL DEFAULT 0,
    PRIMARY KEY(tenant_id,variant_id),
    FOREIGN KEY(tenant_id,variant_id) REFERENCES liveventas_private.variants(tenant_id,id),
    CHECK(on_hand>=0 AND reserved>=0 AND reserved<=on_hand)
);
CREATE TABLE liveventas_private.stock_movements (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    variant_id uuid NOT NULL,
    delta_on_hand bigint NOT NULL CHECK(delta_on_hand<>0),
    delta_reserved bigint NOT NULL DEFAULT 0 CHECK(delta_reserved=0),
    resulting_on_hand bigint NOT NULL,
    resulting_reserved bigint NOT NULL,
    reason text NOT NULL CHECK(reason=btrim(reason) AND length(reason) BETWEEN 1 AND 200 AND reason !~ '[[:cntrl:]]'),
    actor_id uuid NOT NULL,
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(tenant_id,id),
    FOREIGN KEY(tenant_id,variant_id) REFERENCES liveventas_private.variants(tenant_id,id),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    CHECK(resulting_on_hand>=0 AND resulting_reserved>=0 AND resulting_reserved<=resulting_on_hand)
);
CREATE INDEX movements_variant ON liveventas_private.stock_movements(tenant_id,variant_id,id);
CREATE TABLE liveventas_private.customers (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    channel text NOT NULL CHECK(channel IN ('TIKTOK','INSTAGRAM','WHATSAPP','MANUAL')),
    handle text NOT NULL CHECK(handle=btrim(handle) AND length(handle) BETWEEN 1 AND 80 AND handle !~ '[[:cntrl:]]'),
    name text CHECK(name=btrim(name) AND length(name) BETWEEN 1 AND 120 AND name !~ '[[:cntrl:]]'),
    contact text CHECK(contact=btrim(contact) AND length(contact) BETWEEN 1 AND 80 AND contact !~ '[[:cntrl:]]'),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(tenant_id,id),
    UNIQUE(tenant_id,channel,handle)
);
CREATE TABLE liveventas_private.catalog_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK(request_hash COLLATE "C" ~ '^[0-9a-f]{64}$'),
    response_code integer NOT NULL,
    product_id uuid,
    variant_id uuid,
    movement_id uuid,
    customer_id uuid,
    product_name text,
    sku text,
    size text,
    color text,
    price_minor bigint CHECK(price_minor>=0),
    active boolean,
    on_hand bigint,
    reserved bigint,
    delta_on_hand bigint CHECK(delta_on_hand<>0),
    reason text,
    customer_channel text,
    customer_handle text,
    customer_name text,
    customer_contact text,
    result_created_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,actor_id,operation,key),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,product_id) REFERENCES liveventas_private.products(tenant_id,id),
    FOREIGN KEY(tenant_id,variant_id) REFERENCES liveventas_private.variants(tenant_id,id),
    FOREIGN KEY(tenant_id,movement_id) REFERENCES liveventas_private.stock_movements(tenant_id,id),
    FOREIGN KEY(tenant_id,customer_id) REFERENCES liveventas_private.customers(tenant_id,id),
    CHECK(on_hand>=0 AND reserved>=0 AND reserved<=on_hand),
    CHECK(
        (operation IN ('CREATE_PRODUCT','ADD_VARIANT','SET_VARIANT_ACTIVE')
            AND response_code=CASE WHEN operation='SET_VARIANT_ACTIVE' THEN 200 ELSE 201 END
            AND num_nulls(product_id,variant_id,product_name,sku,size,color,price_minor,active,on_hand,reserved)=0
            AND num_nonnulls(movement_id,customer_id,delta_on_hand,reason,customer_channel,customer_handle,customer_name,customer_contact)=0)
        OR (operation='ADJUST_STOCK' AND response_code=201
            AND num_nulls(variant_id,movement_id,on_hand,reserved,delta_on_hand,reason)=0
            AND num_nonnulls(product_id,product_name,sku,size,color,price_minor,active,customer_id,customer_channel,customer_handle,customer_name,customer_contact)=0)
        OR (operation='CREATE_CUSTOMER' AND response_code=201
            AND num_nulls(customer_id,customer_channel,customer_handle)=0
            AND num_nonnulls(product_id,variant_id,movement_id,product_name,sku,size,color,price_minor,active,on_hand,reserved,delta_on_hand,reason)=0)
    )
);

ALTER TABLE liveventas_private.products ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.products FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.variants ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.variants FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.inventory ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.inventory FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.stock_movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.stock_movements FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.customers ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.customers FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.catalog_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.catalog_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY products_read ON liveventas_private.products FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=products.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY products_create ON liveventas_private.products FOR INSERT TO liveventas_runtime
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=products.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY variants_read ON liveventas_private.variants FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=variants.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY variants_create ON liveventas_private.variants FOR INSERT TO liveventas_runtime
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=variants.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY variants_update ON liveventas_private.variants FOR UPDATE TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=variants.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=variants.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY inventory_read ON liveventas_private.inventory FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY inventory_create ON liveventas_private.inventory FOR INSERT TO liveventas_runtime
WITH CHECK(on_hand=0 AND reserved=0 AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY inventory_update ON liveventas_private.inventory FOR UPDATE TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY movements_read ON liveventas_private.stock_movements FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=stock_movements.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY movements_create ON liveventas_private.stock_movements FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=stock_movements.tenant_id AND m.user_id=actor_id AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY customers_read ON liveventas_private.customers FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=customers.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY customers_create ON liveventas_private.customers FOR INSERT TO liveventas_runtime
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=customers.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY catalog_requests_read ON liveventas_private.catalog_requests FOR SELECT TO liveventas_runtime
USING(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=catalog_requests.tenant_id AND m.user_id=actor_id AND m.status='ACTIVE' AND (operation='CREATE_CUSTOMER' OR m.role='OWNER')));
CREATE POLICY catalog_requests_create ON liveventas_private.catalog_requests FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=catalog_requests.tenant_id AND m.user_id=actor_id AND m.status='ACTIVE' AND (operation='CREATE_CUSTOMER' OR m.role='OWNER')));

REVOKE ALL ON liveventas_private.products,liveventas_private.variants,liveventas_private.inventory,liveventas_private.stock_movements,liveventas_private.customers,liveventas_private.catalog_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.products,liveventas_private.variants,liveventas_private.inventory,liveventas_private.stock_movements,liveventas_private.customers,liveventas_private.catalog_requests TO liveventas_runtime;
GRANT INSERT(id,tenant_id,name) ON liveventas_private.products TO liveventas_runtime;
GRANT INSERT(id,tenant_id,product_id,sku,size,color,price_minor) ON liveventas_private.variants TO liveventas_runtime;
GRANT UPDATE(active) ON liveventas_private.variants TO liveventas_runtime;
GRANT INSERT(tenant_id,variant_id) ON liveventas_private.inventory TO liveventas_runtime;
GRANT UPDATE(on_hand) ON liveventas_private.inventory TO liveventas_runtime;
GRANT INSERT(id,tenant_id,variant_id,delta_on_hand,resulting_on_hand,resulting_reserved,reason,actor_id,request_id) ON liveventas_private.stock_movements TO liveventas_runtime;
GRANT INSERT(id,tenant_id,channel,handle,name,contact) ON liveventas_private.customers TO liveventas_runtime;
GRANT INSERT(tenant_id,actor_id,operation,key,request_hash,response_code,product_id,variant_id,movement_id,customer_id,product_name,sku,size,color,price_minor,active,on_hand,reserved,delta_on_hand,reason,customer_channel,customer_handle,customer_name,customer_contact,result_created_at) ON liveventas_private.catalog_requests TO liveventas_runtime;
RESET ROLE;
