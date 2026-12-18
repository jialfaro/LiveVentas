-- Retención y vencimiento. Las transacciones y la decisión de estado viven en Rust.
SET LOCAL ROLE liveventas_migrator;

ALTER TABLE liveventas_private.orders
    ADD COLUMN expires_at timestamptz,
    DROP CONSTRAINT orders_kind_check,
    DROP CONSTRAINT orders_commercial_status_check,
    ADD CONSTRAINT orders_hold_state CHECK(
        (kind='SALE' AND commercial_status='CONFIRMED' AND expires_at IS NULL) OR
        (kind='RESERVATION' AND commercial_status IN ('HELD','EXPIRED','REVIEW_REQUIRED')
         AND fulfillment_status='PENDING' AND expires_at IS NOT NULL AND expires_at>created_at)
    );
CREATE INDEX orders_due_holds ON liveventas_private.orders(tenant_id,expires_at,id)
    WHERE kind='RESERVATION' AND commercial_status='HELD';
CREATE INDEX order_items_variant ON liveventas_private.order_items(tenant_id,variant_id,order_id);

ALTER TABLE liveventas_private.sale_requests
    DROP CONSTRAINT sale_requests_operation_check,
    ADD CONSTRAINT sale_requests_order_operation CHECK(operation IN ('CONFIRM_SALE','CREATE_RESERVATION')),
    ADD CONSTRAINT sale_requests_shared_key UNIQUE(tenant_id,actor_id,key);

CREATE TABLE liveventas_private.reservation_status_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    order_id uuid NOT NULL,
    from_status text NOT NULL CHECK(from_status='HELD'),
    to_status text NOT NULL CHECK(to_status IN ('EXPIRED','REVIEW_REQUIRED')),
    actor_id uuid NOT NULL,
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    created_txid bigint NOT NULL DEFAULT txid_current(),
    UNIQUE(tenant_id,order_id,to_status),
    FOREIGN KEY(tenant_id,order_id) REFERENCES liveventas_private.orders(tenant_id,id),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id)
);
ALTER TABLE liveventas_private.reservation_status_history ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.reservation_status_history FORCE ROW LEVEL SECURITY;
CREATE POLICY reservation_history_read ON liveventas_private.reservation_status_history FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m
             WHERE m.tenant_id=reservation_status_history.tenant_id
               AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY reservation_history_expire ON liveventas_private.reservation_status_history FOR INSERT TO liveventas_runtime
WITH CHECK(order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND created_txid=txid_current()
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o
        WHERE o.tenant_id=reservation_status_history.tenant_id AND o.id=reservation_status_history.order_id
          AND o.kind='RESERVATION' AND o.commercial_status='HELD' AND o.expires_at<=clock_timestamp()
          AND (reservation_status_history.to_status='REVIEW_REQUIRED')=EXISTS(
              SELECT 1 FROM liveventas_private.payment_entries p WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id)));

ALTER TABLE liveventas_private.stock_movements
    ADD COLUMN movement_kind text NOT NULL DEFAULT 'DIRECT',
    ADD COLUMN recorded_txid bigint NOT NULL DEFAULT txid_current(),
    ADD COLUMN previous_effect text GENERATED ALWAYS AS
        (CASE WHEN movement_kind='RELEASE' THEN 'HOLD' END) STORED,
    DROP CONSTRAINT stock_movements_delta_on_hand_check,
    DROP CONSTRAINT stock_movements_delta_reserved_check,
    ADD CONSTRAINT stock_movement_effect CHECK(
        (movement_kind='DIRECT' AND delta_on_hand<>0 AND delta_reserved=0) OR
        (movement_kind='HOLD' AND order_id IS NOT NULL AND delta_on_hand=0 AND delta_reserved>0) OR
        (movement_kind='RELEASE' AND order_id IS NOT NULL AND delta_on_hand=0 AND delta_reserved<0)
    );
DROP INDEX liveventas_private.movements_once_per_sale_line;
CREATE UNIQUE INDEX movements_once_per_order_effect
    ON liveventas_private.stock_movements(tenant_id,order_id,variant_id,movement_kind);
ALTER TABLE liveventas_private.stock_movements ADD CONSTRAINT release_requires_hold
    FOREIGN KEY(tenant_id,order_id,variant_id,previous_effect)
    REFERENCES liveventas_private.stock_movements(tenant_id,order_id,variant_id,movement_kind);

ALTER POLICY orders_create ON liveventas_private.orders
WITH CHECK(created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND created_txid=txid_current() AND fulfillment_status='PENDING'
    AND (kind='SALE' OR (commercial_status='HELD' AND EXISTS(
        SELECT 1 FROM liveventas_private.tenants t WHERE t.id=orders.tenant_id
          AND orders.expires_at=statement_timestamp()+make_interval(mins => t.reservation_ttl_minutes))))
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=orders.created_by AND m.status='ACTIVE')
    AND (live_session_id IS NULL OR EXISTS(SELECT 1 FROM liveventas_private.live_sessions l
        WHERE l.tenant_id=orders.tenant_id AND l.id=orders.live_session_id
          AND l.closed_at IS NULL AND l.channel=orders.channel)));

ALTER POLICY sale_requests_create ON liveventas_private.sale_requests
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=sale_requests.tenant_id
        AND o.id=sale_requests.order_id AND o.created_by=sale_requests.actor_id AND o.created_txid=txid_current()
        AND ((o.kind='SALE' AND sale_requests.operation='CONFIRM_SALE') OR
             (o.kind='RESERVATION' AND sale_requests.operation='CREATE_RESERVATION'))));

ALTER POLICY orders_operation_lock ON liveventas_private.orders
USING(commercial_status='CONFIRMED' AND id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND current_setting('liveventas.order_operation',true) IN ('RECORD_PAYMENT','CHANGE_FULFILLMENT')
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(commercial_status='CONFIRMED' AND id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND current_setting('liveventas.order_operation',true)='CHANGE_FULFILLMENT'
    AND EXISTS(SELECT 1 FROM liveventas_private.order_status_history h WHERE h.tenant_id=orders.tenant_id
        AND h.order_id=orders.id AND h.created_txid=txid_current()
        AND h.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
        AND h.to_status=orders.fulfillment_status));

-- La FK compuesta garantiza pertenencia de la línea al pedido. Su lectura
-- comprueba membresía directamente porque la policy de vencimiento la consulta.
ALTER POLICY order_items_read ON liveventas_private.order_items
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=order_items.tenant_id
    AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));

CREATE POLICY orders_expire ON liveventas_private.orders FOR UPDATE TO liveventas_runtime
USING(kind='RESERVATION' AND commercial_status='HELD'
    AND id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(kind='RESERVATION' AND commercial_status IN ('EXPIRED','REVIEW_REQUIRED')
    AND id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h WHERE h.tenant_id=orders.tenant_id
        AND h.order_id=orders.id AND h.to_status=orders.commercial_status AND h.created_txid=txid_current()
        AND h.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid)
    AND (commercial_status='REVIEW_REQUIRED' OR NOT EXISTS(
        SELECT 1 FROM liveventas_private.order_items x WHERE x.tenant_id=orders.tenant_id AND x.order_id=orders.id
          AND NOT EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
                         JOIN liveventas_private.inventory i ON i.tenant_id=s.tenant_id AND i.variant_id=s.variant_id
                         WHERE s.tenant_id=x.tenant_id AND s.order_id=x.order_id AND s.variant_id=x.variant_id
                           AND s.movement_kind='RELEASE' AND s.recorded_txid=txid_current()
                           AND s.resulting_on_hand=i.on_hand AND s.resulting_reserved=i.reserved))));

-- El próximo balance solo puede coincidir con un movimiento nuevo, inmutable
-- y acotado a la fila, al actor y al contexto de la operación.
CREATE POLICY inventory_previous_balance ON liveventas_private.inventory AS RESTRICTIVE FOR UPDATE TO liveventas_runtime
USING(nullif(current_setting('liveventas.stock_movement',true),'') IS NULL OR EXISTS(
    SELECT 1 FROM liveventas_private.stock_movements s
    WHERE s.id=nullif(current_setting('liveventas.stock_movement',true),'')::uuid
      AND s.tenant_id=inventory.tenant_id AND s.variant_id=inventory.variant_id
      AND s.recorded_txid=txid_current()
      AND s.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
      AND s.resulting_on_hand-inventory.on_hand=s.delta_on_hand
      AND s.resulting_reserved-inventory.reserved=s.delta_reserved))
WITH CHECK(true);

ALTER POLICY inventory_update ON liveventas_private.inventory
USING(nullif(current_setting('liveventas.sale_order',true),'') IS NULL
    AND nullif(current_setting('liveventas.expiring_order',true),'') IS NULL
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=inventory.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'))
WITH CHECK(nullif(current_setting('liveventas.sale_order',true),'') IS NULL
    AND nullif(current_setting('liveventas.expiring_order',true),'') IS NULL
    AND EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
        WHERE s.id=nullif(current_setting('liveventas.stock_movement',true),'')::uuid
          AND s.tenant_id=inventory.tenant_id AND s.variant_id=inventory.variant_id
          AND s.order_id IS NULL AND s.movement_kind='DIRECT' AND s.recorded_txid=txid_current()
          AND s.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND s.resulting_on_hand=inventory.on_hand AND s.resulting_reserved=inventory.reserved));

ALTER POLICY inventory_sale ON liveventas_private.inventory
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
        WHERE s.id=nullif(current_setting('liveventas.stock_movement',true),'')::uuid
          AND s.tenant_id=inventory.tenant_id AND s.variant_id=inventory.variant_id
          AND s.order_id=nullif(current_setting('liveventas.sale_order',true),'')::uuid
          AND s.movement_kind IN ('DIRECT','HOLD') AND s.recorded_txid=txid_current()
          AND s.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND s.resulting_on_hand=inventory.on_hand AND s.resulting_reserved=inventory.reserved));

CREATE POLICY inventory_release ON liveventas_private.inventory FOR UPDATE TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h JOIN liveventas_private.order_items x
              ON x.tenant_id=h.tenant_id AND x.order_id=h.order_id
        WHERE x.tenant_id=inventory.tenant_id AND x.variant_id=inventory.variant_id
          AND h.order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
          AND h.to_status='EXPIRED' AND h.created_txid=txid_current()
          AND h.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
        WHERE s.id=nullif(current_setting('liveventas.stock_movement',true),'')::uuid
          AND s.tenant_id=inventory.tenant_id AND s.variant_id=inventory.variant_id
          AND s.order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
          AND s.movement_kind='RELEASE' AND s.recorded_txid=txid_current()
          AND s.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND s.resulting_on_hand=inventory.on_hand AND s.resulting_reserved=inventory.reserved));

ALTER POLICY movements_create ON liveventas_private.stock_movements
WITH CHECK(order_id IS NULL AND movement_kind='DIRECT' AND recorded_txid=txid_current()
    AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=stock_movements.tenant_id
        AND m.user_id=stock_movements.actor_id AND m.status='ACTIVE' AND m.role='OWNER')
    AND EXISTS(SELECT 1 FROM liveventas_private.inventory i
        WHERE i.tenant_id=stock_movements.tenant_id AND i.variant_id=stock_movements.variant_id
          AND stock_movements.resulting_on_hand-i.on_hand=stock_movements.delta_on_hand
          AND stock_movements.resulting_reserved=i.reserved));

ALTER POLICY movements_sale ON liveventas_private.stock_movements
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.sale_order',true),'')::uuid AND recorded_txid=txid_current()
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o
        JOIN liveventas_private.order_items x ON x.tenant_id=o.tenant_id AND x.order_id=o.id
        JOIN liveventas_private.inventory i ON i.tenant_id=x.tenant_id AND i.variant_id=x.variant_id
        WHERE o.tenant_id=stock_movements.tenant_id AND o.id=stock_movements.order_id
          AND o.created_txid=txid_current() AND o.created_by=stock_movements.actor_id
          AND x.variant_id=stock_movements.variant_id
          AND x.stock_after=stock_movements.resulting_on_hand AND x.reserved_snapshot=stock_movements.resulting_reserved
          AND stock_movements.resulting_on_hand-i.on_hand=stock_movements.delta_on_hand
          AND stock_movements.resulting_reserved-i.reserved=stock_movements.delta_reserved
          AND ((o.kind='SALE' AND stock_movements.movement_kind='DIRECT' AND -x.qty=stock_movements.delta_on_hand)
            OR (o.kind='RESERVATION' AND o.commercial_status='HELD'
                AND stock_movements.movement_kind='HOLD' AND x.qty=stock_movements.delta_reserved))));

CREATE POLICY movements_release ON liveventas_private.stock_movements FOR INSERT TO liveventas_runtime
WITH CHECK(movement_kind='RELEASE' AND recorded_txid=txid_current()
    AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h
        JOIN liveventas_private.order_items x ON x.tenant_id=h.tenant_id AND x.order_id=h.order_id
        JOIN liveventas_private.inventory i ON i.tenant_id=x.tenant_id AND i.variant_id=x.variant_id
        WHERE h.tenant_id=stock_movements.tenant_id AND h.order_id=stock_movements.order_id
          AND h.to_status='EXPIRED' AND h.created_txid=txid_current() AND h.actor_id=stock_movements.actor_id
          AND x.variant_id=stock_movements.variant_id AND stock_movements.delta_reserved=-x.qty
          AND stock_movements.resulting_on_hand=i.on_hand
          AND stock_movements.resulting_reserved-i.reserved=stock_movements.delta_reserved));

REVOKE ALL ON liveventas_private.reservation_status_history FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.reservation_status_history TO liveventas_runtime;
GRANT INSERT(tenant_id,order_id,from_status,to_status,actor_id,request_id)
    ON liveventas_private.reservation_status_history TO liveventas_runtime;
GRANT INSERT(kind,commercial_status,expires_at), UPDATE(commercial_status) ON liveventas_private.orders TO liveventas_runtime;
GRANT INSERT(movement_kind,delta_reserved) ON liveventas_private.stock_movements TO liveventas_runtime;
GRANT UPDATE(reserved) ON liveventas_private.inventory TO liveventas_runtime;
RESET ROLE;
