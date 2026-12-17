-- Cobros manuales y despacho. Sin edición de asientos ni transiciones previas.
SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.payment_entries (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    order_id uuid NOT NULL,
    kind text NOT NULL DEFAULT 'RECEIPT' CHECK(kind='RECEIPT'),
    method text NOT NULL CHECK(method IN ('YAPE','PLIN','TRANSFERENCIA','EFECTIVO')),
    amount_minor bigint NOT NULL CHECK(amount_minor>0),
    reference text CHECK(reference=btrim(reference) AND length(reference) BETWEEN 1 AND 120 AND reference !~ '[[:cntrl:]]'),
    previous_id uuid,
    paid_after_minor bigint NOT NULL CHECK(paid_after_minor>=amount_minor),
    paid_before_minor bigint GENERATED ALWAYS AS (paid_after_minor-amount_minor) STORED,
    balance_after_minor bigint NOT NULL CHECK(balance_after_minor>=0),
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_txid bigint NOT NULL DEFAULT txid_current(),
    UNIQUE(tenant_id,order_id,id),
    UNIQUE(tenant_id,order_id,id,paid_after_minor),
    UNIQUE(tenant_id,order_id,paid_before_minor),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id),
    FOREIGN KEY(tenant_id,created_by) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,order_id,previous_id,paid_before_minor)
        REFERENCES liveventas_private.payment_entries(tenant_id,order_id,id,paid_after_minor),
    CHECK((previous_id IS NULL)=(paid_before_minor=0))
);
CREATE INDEX payment_tail ON liveventas_private.payment_entries(tenant_id,order_id,paid_after_minor DESC);
CREATE INDEX payment_date ON liveventas_private.payment_entries(tenant_id,created_at,id);

CREATE TABLE liveventas_private.order_status_history (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    order_id uuid NOT NULL,
    from_status text NOT NULL,
    to_status text NOT NULL,
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_txid bigint NOT NULL DEFAULT txid_current(),
    UNIQUE(tenant_id,order_id,id),
    UNIQUE(tenant_id,order_id,to_status),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id),
    FOREIGN KEY(tenant_id,created_by) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    CHECK((from_status='PENDING' AND to_status='PREPARING') OR
          (from_status='PREPARING' AND to_status IN ('SHIPPED','DELIVERED')) OR
          (from_status='SHIPPED' AND to_status='DELIVERED'))
);

CREATE TABLE liveventas_private.order_operation_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    operation text NOT NULL CHECK(operation IN ('RECORD_PAYMENT','CHANGE_FULFILLMENT')),
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK(request_hash COLLATE "C" ~ '^[0-9a-f]{64}$'),
    order_id uuid NOT NULL,
    payment_id uuid,
    transition_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,actor_id,operation,key),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id),
    FOREIGN KEY(tenant_id,order_id,payment_id) REFERENCES liveventas_private.payment_entries(tenant_id,order_id,id),
    FOREIGN KEY(tenant_id,order_id,transition_id) REFERENCES liveventas_private.order_status_history(tenant_id,order_id,id),
    CHECK((payment_id IS NOT NULL)=(operation='RECORD_PAYMENT') AND
          (transition_id IS NOT NULL)=(operation='CHANGE_FULFILLMENT'))
);

ALTER TABLE liveventas_private.payment_entries ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.payment_entries FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_status_history ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_status_history FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_operation_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.order_operation_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY payment_read ON liveventas_private.payment_entries FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=payment_entries.tenant_id
    AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));

CREATE POLICY payment_record ON liveventas_private.payment_entries FOR INSERT TO liveventas_runtime
WITH CHECK(current_setting('liveventas.order_operation',true)='RECORD_PAYMENT'
    AND order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=payment_entries.tenant_id
        AND o.id=payment_entries.order_id AND o.commercial_status='CONFIRMED'
        AND payment_entries.paid_after_minor<=o.total_minor
        AND payment_entries.balance_after_minor=o.total_minor-payment_entries.paid_after_minor));

CREATE POLICY status_history_read ON liveventas_private.order_status_history FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=order_status_history.tenant_id
    AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));

CREATE POLICY status_history_create ON liveventas_private.order_status_history FOR INSERT TO liveventas_runtime
WITH CHECK(current_setting('liveventas.order_operation',true)='CHANGE_FULFILLMENT'
    AND order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=order_status_history.tenant_id
        AND o.id=order_status_history.order_id AND o.commercial_status='CONFIRMED'
        AND o.fulfillment_status=order_status_history.from_status
        AND o.total_minor=coalesce((SELECT max(p.paid_after_minor) FROM liveventas_private.payment_entries p
           WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id),0)));

-- Ambos casos toman lock de la orden. Solo despacho puede cambiar la etapa.
CREATE POLICY orders_operation_lock ON liveventas_private.orders FOR UPDATE TO liveventas_runtime
USING(id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND current_setting('liveventas.order_operation',true) IN ('RECORD_PAYMENT','CHANGE_FULFILLMENT')
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND current_setting('liveventas.order_operation',true)='CHANGE_FULFILLMENT'
    AND EXISTS(SELECT 1 FROM liveventas_private.order_status_history h WHERE h.tenant_id=orders.tenant_id
        AND h.order_id=orders.id AND h.created_txid=txid_current()
        AND h.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
        AND h.to_status=orders.fulfillment_status));

CREATE POLICY order_operation_requests_read ON liveventas_private.order_operation_requests FOR SELECT TO liveventas_runtime
USING(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=order_operation_requests.tenant_id
        AND m.user_id=order_operation_requests.actor_id AND m.status='ACTIVE'));

CREATE POLICY order_operation_requests_create ON liveventas_private.order_operation_requests FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND operation=current_setting('liveventas.order_operation',true)
    AND (EXISTS(SELECT 1 FROM liveventas_private.payment_entries p WHERE p.tenant_id=order_operation_requests.tenant_id
           AND p.order_id=order_operation_requests.order_id AND p.id=order_operation_requests.payment_id
           AND p.created_by=order_operation_requests.actor_id AND p.created_txid=txid_current())
        OR EXISTS(SELECT 1 FROM liveventas_private.order_status_history h WHERE h.tenant_id=order_operation_requests.tenant_id
           AND h.order_id=order_operation_requests.order_id AND h.id=order_operation_requests.transition_id
           AND h.created_by=order_operation_requests.actor_id AND h.created_txid=txid_current())));

REVOKE ALL ON liveventas_private.payment_entries,liveventas_private.order_status_history,liveventas_private.order_operation_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.payment_entries,liveventas_private.order_status_history,liveventas_private.order_operation_requests TO liveventas_runtime;
GRANT INSERT(id,tenant_id,order_id,method,amount_minor,reference,previous_id,paid_after_minor,balance_after_minor,created_by)
    ON liveventas_private.payment_entries TO liveventas_runtime;
GRANT INSERT(id,tenant_id,order_id,from_status,to_status,created_by) ON liveventas_private.order_status_history TO liveventas_runtime;
GRANT INSERT(tenant_id,actor_id,operation,key,request_hash,order_id,payment_id,transition_id) ON liveventas_private.order_operation_requests TO liveventas_runtime;
GRANT UPDATE(fulfillment_status) ON liveventas_private.orders TO liveventas_runtime;
RESET ROLE;
