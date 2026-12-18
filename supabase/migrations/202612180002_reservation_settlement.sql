-- Secuencia para cobros y devoluciones, y resolución de reservas en una transacción Rust.
SET LOCAL ROLE liveventas_migrator;

ALTER TABLE liveventas_private.payment_entries ADD COLUMN entry_number bigint;
-- El orden anterior era estrictamente creciente dentro de cada pedido.
-- El backfill corre con el propietario, bajo el lock DDL de esta transacción.
ALTER TABLE liveventas_private.payment_entries NO FORCE ROW LEVEL SECURITY;
WITH legacy AS (
    SELECT id,row_number() OVER (PARTITION BY tenant_id,order_id ORDER BY paid_after_minor) AS number
    FROM liveventas_private.payment_entries
)
UPDATE liveventas_private.payment_entries p SET entry_number=legacy.number
FROM legacy WHERE p.id=legacy.id;
ALTER TABLE liveventas_private.payment_entries FORCE ROW LEVEL SECURITY;

ALTER TABLE liveventas_private.payment_entries
    DROP CONSTRAINT payment_entries_tenant_id_order_id_previous_id_paid_before_fkey,
    DROP CONSTRAINT payment_entries_tenant_id_order_id_id_paid_after_minor_key,
    DROP CONSTRAINT payment_entries_tenant_id_order_id_paid_before_minor_key,
    DROP CONSTRAINT payment_entries_kind_check,
    DROP CONSTRAINT payment_entries_check,
    DROP CONSTRAINT payment_entries_check1,
    ALTER COLUMN entry_number SET NOT NULL,
    ALTER COLUMN paid_before_minor SET EXPRESSION AS
        (CASE WHEN kind='RECEIPT' THEN paid_after_minor-amount_minor ELSE paid_after_minor+amount_minor END),
    ADD COLUMN previous_number bigint GENERATED ALWAYS AS (entry_number-1) STORED,
    ADD CONSTRAINT payment_entry_kind CHECK(kind IN ('RECEIPT','REFUND')),
    ADD CONSTRAINT payment_entry_chain CHECK(entry_number>0 AND paid_before_minor>=0 AND paid_after_minor>=0
        AND ((entry_number=1 AND previous_id IS NULL AND paid_before_minor=0)
             OR (entry_number>1 AND previous_id IS NOT NULL))),
    ADD CONSTRAINT payment_entry_position UNIQUE(tenant_id,order_id,entry_number),
    ADD CONSTRAINT payment_entry_tail UNIQUE(tenant_id,order_id,id,entry_number,paid_after_minor),
    ADD CONSTRAINT payment_entry_predecessor FOREIGN KEY(tenant_id,order_id,previous_id,previous_number,paid_before_minor)
        REFERENCES liveventas_private.payment_entries(tenant_id,order_id,id,entry_number,paid_after_minor);
DROP INDEX liveventas_private.payment_tail;
GRANT INSERT(kind,entry_number) ON liveventas_private.payment_entries TO liveventas_runtime;

ALTER TABLE liveventas_private.orders DROP CONSTRAINT orders_hold_state,
    ADD CONSTRAINT orders_commercial_state CHECK(
        (kind='SALE' AND commercial_status='CONFIRMED' AND expires_at IS NULL) OR
        (kind='RESERVATION' AND commercial_status IN ('HELD','EXPIRED','REVIEW_REQUIRED','CANCELLED','CONFIRMED')
         AND (commercial_status='CONFIRMED' OR fulfillment_status='PENDING')
         AND expires_at IS NOT NULL AND expires_at>created_at)
    );
ALTER TABLE liveventas_private.reservation_status_history
    DROP CONSTRAINT reservation_status_history_from_status_check,
    DROP CONSTRAINT reservation_status_history_to_status_check,
    ADD COLUMN reason text CHECK(reason=btrim(reason) AND length(reason) BETWEEN 1 AND 200 AND reason !~ '[[:cntrl:]]'),
    ADD COLUMN net_paid_minor bigint CHECK(net_paid_minor>=0),
    ADD CONSTRAINT reservation_history_edges CHECK(
        (from_status='HELD' AND to_status IN ('REVIEW_REQUIRED','EXPIRED','CANCELLED','CONFIRMED')) OR
        (from_status='REVIEW_REQUIRED' AND to_status IN ('CANCELLED','CONFIRMED'))),
    ADD CONSTRAINT reservation_history_order_event UNIQUE(tenant_id,order_id,id);
GRANT INSERT(reason,net_paid_minor) ON liveventas_private.reservation_status_history TO liveventas_runtime;

ALTER TABLE liveventas_private.order_operation_requests
    ADD COLUMN reservation_transition_id uuid,
    DROP CONSTRAINT order_operation_requests_check,
    DROP CONSTRAINT order_operation_requests_operation_check,
    ADD CONSTRAINT order_request_result CHECK(
        operation IN ('RECORD_PAYMENT','RECORD_REFUND','CHANGE_FULFILLMENT','CONFIRM_RESERVATION','CANCEL_RESERVATION')
        AND ((payment_id IS NOT NULL)=(operation IN ('RECORD_PAYMENT','RECORD_REFUND')))
        AND ((transition_id IS NOT NULL)=(operation='CHANGE_FULFILLMENT'))
        AND ((reservation_transition_id IS NOT NULL)=(operation IN ('CONFIRM_RESERVATION','CANCEL_RESERVATION')))),
    ADD CONSTRAINT order_request_reservation_transition FOREIGN KEY(tenant_id,order_id,reservation_transition_id)
        REFERENCES liveventas_private.reservation_status_history(tenant_id,order_id,id);
GRANT INSERT(reservation_transition_id) ON liveventas_private.order_operation_requests TO liveventas_runtime;

ALTER TABLE liveventas_private.stock_movements
    DROP CONSTRAINT stock_movement_effect,
    ADD CONSTRAINT stock_movement_effect CHECK(
        (movement_kind='DIRECT' AND delta_on_hand<>0 AND delta_reserved=0) OR
        (movement_kind='HOLD' AND order_id IS NOT NULL AND delta_on_hand=0 AND delta_reserved>0) OR
        (movement_kind='RELEASE' AND order_id IS NOT NULL AND delta_on_hand=0 AND delta_reserved<0) OR
        (movement_kind='CONSUME' AND order_id IS NOT NULL AND delta_on_hand=delta_reserved AND delta_reserved<0)),
    ALTER COLUMN previous_effect SET EXPRESSION AS
        (CASE WHEN movement_kind IN ('RELEASE','CONSUME') THEN 'HOLD' END);
CREATE UNIQUE INDEX movements_once_per_hold_exit
    ON liveventas_private.stock_movements(tenant_id,order_id,variant_id)
    WHERE movement_kind IN ('RELEASE','CONSUME');

ALTER POLICY payment_record ON liveventas_private.payment_entries
WITH CHECK(order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid AND created_txid=txid_current()
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o
        JOIN liveventas_private.memberships m ON m.tenant_id=o.tenant_id
        WHERE o.tenant_id=payment_entries.tenant_id AND o.id=payment_entries.order_id
          AND m.user_id=payment_entries.created_by AND m.status='ACTIVE'
          AND payment_entries.paid_after_minor<=o.total_minor
          AND payment_entries.balance_after_minor=o.total_minor-payment_entries.paid_after_minor
          AND (
            (payment_entries.kind='RECEIPT' AND current_setting('liveventas.order_operation',true)='RECORD_PAYMENT'
             AND o.commercial_status='CONFIRMED' AND nullif(current_setting('liveventas.expiring_order',true),'') IS NULL)
            OR (o.kind='RESERVATION' AND o.id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
                AND (
                  (payment_entries.kind='RECEIPT' AND current_setting('liveventas.order_operation',true)='RECORD_PAYMENT'
                   AND ((o.commercial_status='HELD' AND o.expires_at>statement_timestamp()
                         AND current_setting('liveventas.review_resolution',true) IS DISTINCT FROM '1')
                     OR (o.commercial_status='REVIEW_REQUIRED' AND m.role='OWNER'
                         AND current_setting('liveventas.review_resolution',true)='1')))
                  OR (payment_entries.kind='REFUND' AND current_setting('liveventas.order_operation',true)='RECORD_REFUND'
                      AND o.commercial_status='REVIEW_REQUIRED' AND m.role='OWNER'))))));

ALTER POLICY reservation_history_expire ON liveventas_private.reservation_status_history
WITH CHECK(order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND created_txid=txid_current()
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o
        JOIN liveventas_private.memberships m ON m.tenant_id=o.tenant_id
        WHERE o.tenant_id=reservation_status_history.tenant_id AND o.id=reservation_status_history.order_id
          AND m.user_id=reservation_status_history.actor_id AND m.status='ACTIVE'
          AND o.kind='RESERVATION' AND o.commercial_status=reservation_status_history.from_status
          AND reservation_status_history.net_paid_minor=coalesce((SELECT p.paid_after_minor
             FROM liveventas_private.payment_entries p WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id
             ORDER BY p.entry_number DESC LIMIT 1),0)
          AND (
            (reservation_status_history.reason IS NULL AND o.commercial_status='HELD'
             AND o.expires_at<=statement_timestamp()
             AND ((reservation_status_history.to_status='EXPIRED' AND reservation_status_history.net_paid_minor=0)
               OR (reservation_status_history.to_status='REVIEW_REQUIRED' AND reservation_status_history.net_paid_minor>0)))
            OR (reservation_status_history.reason IS NULL AND reservation_status_history.to_status='CONFIRMED'
                AND current_setting('liveventas.order_operation',true)='CONFIRM_RESERVATION'
                AND reservation_status_history.net_paid_minor=o.total_minor
                AND ((o.commercial_status='HELD' AND o.expires_at>statement_timestamp())
                  OR (o.commercial_status='REVIEW_REQUIRED' AND m.role='OWNER')))
            OR (reservation_status_history.reason IS NOT NULL
                AND current_setting('liveventas.order_operation',true)='CANCEL_RESERVATION'
                AND ((o.commercial_status='HELD' AND o.expires_at>statement_timestamp()
                     AND ((reservation_status_history.to_status='CANCELLED' AND reservation_status_history.net_paid_minor=0)
                       OR (reservation_status_history.to_status='REVIEW_REQUIRED' AND reservation_status_history.net_paid_minor>0
                           AND m.role='OWNER')))
                  OR (o.commercial_status='REVIEW_REQUIRED' AND m.role='OWNER'
                      AND reservation_status_history.to_status='CANCELLED' AND reservation_status_history.net_paid_minor=0))))));

ALTER POLICY orders_expire ON liveventas_private.orders
USING(kind='RESERVATION' AND id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=orders.tenant_id
        AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(kind='RESERVATION' AND commercial_status IN ('EXPIRED','REVIEW_REQUIRED','CANCELLED','CONFIRMED')
    AND fulfillment_status='PENDING' AND id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h WHERE h.tenant_id=orders.tenant_id
        AND h.order_id=orders.id AND h.to_status=orders.commercial_status AND h.created_txid=txid_current()
        AND h.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid)
    AND (commercial_status='REVIEW_REQUIRED' OR NOT EXISTS(
        SELECT 1 FROM liveventas_private.order_items x WHERE x.tenant_id=orders.tenant_id AND x.order_id=orders.id
          AND NOT EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
                         JOIN liveventas_private.inventory i ON i.tenant_id=s.tenant_id AND i.variant_id=s.variant_id
                         WHERE s.tenant_id=x.tenant_id AND s.order_id=x.order_id AND s.variant_id=x.variant_id
                           AND s.movement_kind=CASE WHEN orders.commercial_status='CONFIRMED' THEN 'CONSUME' ELSE 'RELEASE' END
                           AND s.recorded_txid=txid_current()
                           AND s.resulting_on_hand=i.on_hand AND s.resulting_reserved=i.reserved))));

ALTER POLICY inventory_release ON liveventas_private.inventory
USING(EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h JOIN liveventas_private.order_items x
              ON x.tenant_id=h.tenant_id AND x.order_id=h.order_id
        WHERE x.tenant_id=inventory.tenant_id AND x.variant_id=inventory.variant_id
          AND h.order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
          AND h.to_status IN ('EXPIRED','CANCELLED','CONFIRMED') AND h.created_txid=txid_current()
          AND h.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid))
WITH CHECK(EXISTS(SELECT 1 FROM liveventas_private.stock_movements s
        WHERE s.id=nullif(current_setting('liveventas.stock_movement',true),'')::uuid
          AND s.tenant_id=inventory.tenant_id AND s.variant_id=inventory.variant_id
          AND s.order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
          AND s.movement_kind IN ('RELEASE','CONSUME') AND s.recorded_txid=txid_current()
          AND s.actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND s.resulting_on_hand=inventory.on_hand AND s.resulting_reserved=inventory.reserved));

ALTER POLICY movements_release ON liveventas_private.stock_movements
WITH CHECK(movement_kind IN ('RELEASE','CONSUME') AND recorded_txid=txid_current()
    AND actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.expiring_order',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h
        JOIN liveventas_private.order_items x ON x.tenant_id=h.tenant_id AND x.order_id=h.order_id
        JOIN liveventas_private.inventory i ON i.tenant_id=x.tenant_id AND i.variant_id=x.variant_id
        WHERE h.tenant_id=stock_movements.tenant_id AND h.order_id=stock_movements.order_id
          AND h.created_txid=txid_current() AND h.actor_id=stock_movements.actor_id
          AND x.variant_id=stock_movements.variant_id AND stock_movements.delta_reserved=-x.qty
          AND stock_movements.resulting_on_hand-i.on_hand=stock_movements.delta_on_hand
          AND stock_movements.resulting_reserved-i.reserved=stock_movements.delta_reserved
          AND ((h.to_status IN ('EXPIRED','CANCELLED') AND stock_movements.movement_kind='RELEASE')
            OR (h.to_status='CONFIRMED' AND stock_movements.movement_kind='CONSUME'))));

ALTER POLICY status_history_create ON liveventas_private.order_status_history
WITH CHECK(current_setting('liveventas.order_operation',true)='CHANGE_FULFILLMENT'
    AND order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.orders o WHERE o.tenant_id=order_status_history.tenant_id
        AND o.id=order_status_history.order_id AND o.commercial_status='CONFIRMED'
        AND o.fulfillment_status=order_status_history.from_status
        AND o.total_minor=coalesce((SELECT p.paid_after_minor FROM liveventas_private.payment_entries p
           WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id ORDER BY p.entry_number DESC LIMIT 1),0)));

ALTER POLICY order_operation_requests_create ON liveventas_private.order_operation_requests
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND order_id=nullif(current_setting('liveventas.operation_order',true),'')::uuid
    AND operation=current_setting('liveventas.order_operation',true)
    AND (EXISTS(SELECT 1 FROM liveventas_private.payment_entries p WHERE p.tenant_id=order_operation_requests.tenant_id
           AND p.order_id=order_operation_requests.order_id AND p.id=order_operation_requests.payment_id
           AND p.created_by=order_operation_requests.actor_id AND p.created_txid=txid_current()
           AND (p.kind='REFUND')=(order_operation_requests.operation='RECORD_REFUND'))
        OR EXISTS(SELECT 1 FROM liveventas_private.order_status_history h WHERE h.tenant_id=order_operation_requests.tenant_id
           AND h.order_id=order_operation_requests.order_id AND h.id=order_operation_requests.transition_id
           AND h.created_by=order_operation_requests.actor_id AND h.created_txid=txid_current())
        OR EXISTS(SELECT 1 FROM liveventas_private.reservation_status_history h WHERE h.tenant_id=order_operation_requests.tenant_id
           AND h.order_id=order_operation_requests.order_id AND h.id=order_operation_requests.reservation_transition_id
           AND h.actor_id=order_operation_requests.actor_id AND h.created_txid=txid_current()
           AND ((h.to_status='CONFIRMED' AND order_operation_requests.operation='CONFIRM_RESERVATION')
             OR (h.reason IS NOT NULL AND order_operation_requests.operation='CANCEL_RESERVATION')))));
RESET ROLE;
