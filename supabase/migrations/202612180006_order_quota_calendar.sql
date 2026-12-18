-- Un pedido y su cupo mensual pertenecen al instante de la sentencia de alta.
SET LOCAL ROLE liveventas_migrator;

CREATE FUNCTION liveventas_private.lima_month_start(instant timestamptz)
RETURNS date
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
SET search_path = pg_catalog
RETURN date_trunc('month', instant AT TIME ZONE 'America/Lima')::date;

REVOKE ALL ON FUNCTION liveventas_private.lima_month_start(timestamptz) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION liveventas_private.lima_month_start(timestamptz) TO liveventas_runtime;

ALTER TABLE liveventas_private.orders ALTER COLUMN created_at SET DEFAULT statement_timestamp();

ALTER POLICY order_usage_create ON liveventas_private.order_usage
WITH CHECK (used=1 AND month_start=liveventas_private.lima_month_start(statement_timestamp())
    AND EXISTS (SELECT 1 FROM liveventas_private.effective_subscriptions s
        WHERE s.tenant_id=order_usage.tenant_id AND s.max_orders>=1));

ALTER POLICY order_usage_update ON liveventas_private.order_usage
USING (month_start=liveventas_private.lima_month_start(statement_timestamp())
    AND EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=order_usage.tenant_id
          AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));

RESET ROLE;
