CREATE ROLE liveventas_operator NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS;
SET LOCAL ROLE liveventas_migrator;
GRANT USAGE ON SCHEMA liveventas_private TO liveventas_operator;

CREATE TABLE liveventas_private.operator_memberships (
    user_id uuid PRIMARY KEY REFERENCES auth.users(id),
    role text NOT NULL CHECK (role='OPERATOR'),
    status text NOT NULL CHECK (status IN ('ACTIVE','INACTIVE'))
);
CREATE TABLE liveventas_private.operator_membership_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES liveventas_private.operator_memberships(user_id),
    status text NOT NULL CHECK (status IN ('ACTIVE','INACTIVE')),
    database_actor name NOT NULL DEFAULT session_user,
    created_at timestamptz NOT NULL DEFAULT statement_timestamp()
);
CREATE TABLE liveventas_private.operator_subscription_activations (
    tenant_id uuid NOT NULL,
    starts_at timestamptz NOT NULL,
    operator_id uuid NOT NULL REFERENCES liveventas_private.operator_memberships(user_id),
    key uuid NOT NULL,
    request_id uuid NOT NULL UNIQUE,
    PRIMARY KEY (tenant_id,operator_id,key),
    UNIQUE (tenant_id,starts_at),
    FOREIGN KEY (tenant_id,starts_at) REFERENCES liveventas_private.subscription_periods(tenant_id,starts_at)
);

ALTER TABLE liveventas_private.operator_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.operator_memberships FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.operator_membership_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.operator_membership_events FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.operator_subscription_activations ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.operator_subscription_activations FORCE ROW LEVEL SECURITY;
REVOKE ALL ON liveventas_private.operator_memberships, liveventas_private.operator_membership_events,
    liveventas_private.operator_subscription_activations FROM PUBLIC,anon,authenticated,liveventas_runtime;

CREATE POLICY operator_membership_self ON liveventas_private.operator_memberships
FOR SELECT TO liveventas_operator
USING (user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid);
GRANT SELECT ON liveventas_private.operator_memberships TO liveventas_operator;

CREATE FUNCTION liveventas_private.is_active_operator()
RETURNS boolean LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog
RETURN EXISTS (
    SELECT 1 FROM liveventas_private.operator_memberships
    WHERE user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
      AND status='ACTIVE' AND role='OPERATOR'
);
REVOKE ALL ON FUNCTION liveventas_private.is_active_operator() FROM PUBLIC,anon,authenticated,liveventas_runtime;
GRANT EXECUTE ON FUNCTION liveventas_private.is_active_operator(),
    liveventas_private.lima_month_start(timestamptz) TO liveventas_operator;

CREATE POLICY operator_tenant_read ON liveventas_private.tenants
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_subscription_read ON liveventas_private.subscriptions
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_period_read ON liveventas_private.subscription_periods
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_variant_count ON liveventas_private.variants
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_order_count ON liveventas_private.order_usage
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_member_count ON liveventas_private.member_capacity
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_activation_read ON liveventas_private.operator_subscription_activations
FOR SELECT TO liveventas_operator USING (liveventas_private.is_active_operator());
CREATE POLICY operator_period_create ON liveventas_private.subscription_periods
FOR INSERT TO liveventas_operator WITH CHECK (
    liveventas_private.is_active_operator() AND starts_at=statement_timestamp()
    AND ends_at=((starts_at AT TIME ZONE 'America/Lima') + interval '1 month') AT TIME ZONE 'America/Lima'
);
CREATE POLICY operator_activation_create ON liveventas_private.operator_subscription_activations
FOR INSERT TO liveventas_operator WITH CHECK (
    liveventas_private.is_active_operator()
    AND operator_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
);

GRANT SELECT (id,name) ON liveventas_private.tenants TO liveventas_operator;
GRANT SELECT (tenant_id,plan_code,status) ON liveventas_private.subscriptions TO liveventas_operator;
GRANT SELECT (tenant_id,plan_code,starts_at,ends_at) ON liveventas_private.subscription_periods TO liveventas_operator;
GRANT SELECT (tenant_id,active) ON liveventas_private.variants TO liveventas_operator;
GRANT SELECT (tenant_id,month_start,used) ON liveventas_private.order_usage TO liveventas_operator;
GRANT SELECT (tenant_id,active_members) ON liveventas_private.member_capacity TO liveventas_operator;
GRANT SELECT ON liveventas_private.plans,liveventas_private.effective_subscriptions,
    liveventas_private.operator_subscription_activations TO liveventas_operator;
GRANT INSERT (tenant_id,plan_code,starts_at,ends_at) ON liveventas_private.subscription_periods TO liveventas_operator;
GRANT INSERT ON liveventas_private.operator_subscription_activations TO liveventas_operator;
RESET ROLE;
