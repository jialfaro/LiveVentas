-- Planes efectivos para lectura y consumo de cuota. La vigencia comercial
-- usa el reloj de la sentencia y no altera los contadores del comercio.
SET LOCAL ROLE liveventas_migrator;

INSERT INTO liveventas_private.plans(code,price_minor,max_variants,max_orders,max_members)
VALUES ('PRO',4900,500,1000,3),('BUSINESS',9900,2000,5000,10)
ON CONFLICT (code) DO NOTHING;

CREATE TABLE liveventas_private.subscription_periods (
    tenant_id uuid NOT NULL REFERENCES liveventas_private.subscriptions(tenant_id),
    plan_code text NOT NULL REFERENCES liveventas_private.plans(code)
        CHECK (plan_code IN ('PRO','BUSINESS')),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id,starts_at),
    CHECK (isfinite(starts_at) AND isfinite(ends_at) AND starts_at<ends_at)
);
ALTER TABLE liveventas_private.subscription_periods ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.subscription_periods FORCE ROW LEVEL SECURITY;
CREATE POLICY subscription_period_read ON liveventas_private.subscription_periods
FOR SELECT TO liveventas_runtime USING (
    EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=subscription_periods.tenant_id
          AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND m.status='ACTIVE')
);
REVOKE ALL ON liveventas_private.subscription_periods FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.subscription_periods TO liveventas_runtime;

CREATE VIEW liveventas_private.effective_subscriptions WITH (security_invoker=true) AS
SELECT s.tenant_id,p.code AS plan_code,p.price_minor,p.max_variants,p.max_orders,p.max_members
FROM liveventas_private.subscriptions s
LEFT JOIN LATERAL (
    SELECT period.plan_code,period.ends_at
    FROM liveventas_private.subscription_periods period
    WHERE period.tenant_id=s.tenant_id AND period.starts_at<=statement_timestamp()
    ORDER BY period.starts_at DESC
    LIMIT 1
) current_period ON true
JOIN liveventas_private.plans p
    ON p.code=CASE
        WHEN current_period.ends_at IS NULL THEN s.plan_code
        WHEN current_period.ends_at>statement_timestamp() THEN current_period.plan_code
        ELSE 'FREE'
    END
WHERE s.status='ACTIVE';
REVOKE ALL ON liveventas_private.effective_subscriptions FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.effective_subscriptions TO liveventas_runtime;

ALTER POLICY capacity_update ON liveventas_private.member_capacity
WITH CHECK (EXISTS (SELECT 1 FROM liveventas_private.effective_subscriptions s
    WHERE s.tenant_id=member_capacity.tenant_id AND member_capacity.active_members<=s.max_members));

ALTER POLICY order_usage_create ON liveventas_private.order_usage
WITH CHECK (used=1 AND month_start=date_trunc('month',now() AT TIME ZONE 'America/Lima')::date
    AND EXISTS (SELECT 1 FROM liveventas_private.effective_subscriptions s
        WHERE s.tenant_id=order_usage.tenant_id AND s.max_orders>=1));

ALTER POLICY order_usage_update ON liveventas_private.order_usage
WITH CHECK (EXISTS (SELECT 1 FROM liveventas_private.effective_subscriptions s
    WHERE s.tenant_id=order_usage.tenant_id AND order_usage.used<=s.max_orders));

RESET ROLE;
