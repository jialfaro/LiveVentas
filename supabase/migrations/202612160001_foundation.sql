-- DDL declarativo. Se aplica una sola vez en transacción por cargo xtask.
CREATE ROLE liveventas_migrator NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
CREATE ROLE liveventas_runtime NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS;
CREATE SCHEMA liveventas_private AUTHORIZATION liveventas_migrator;
REVOKE ALL ON SCHEMA liveventas_private FROM PUBLIC, anon, authenticated;
GRANT USAGE ON SCHEMA liveventas_private TO liveventas_runtime;
GRANT REFERENCES ON auth.users TO liveventas_migrator;
GRANT USAGE ON SCHEMA auth TO liveventas_migrator;
SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.migration_log (version text PRIMARY KEY, sha256 text NOT NULL);
CREATE TABLE liveventas_private.tenants (
    id uuid PRIMARY KEY,
    name text NOT NULL CHECK (length(btrim(name)) > 0),
    slug text NOT NULL UNIQUE CHECK (length(btrim(slug)) > 0),
    timezone text NOT NULL DEFAULT 'America/Lima',
    reservation_ttl_minutes integer NOT NULL DEFAULT 1440 CHECK (reservation_ttl_minutes > 0),
    created_by uuid NOT NULL REFERENCES auth.users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Solo bootstrap dentro de la transacción creadora; no editable por runtime.
    bootstrap_txid bigint NOT NULL DEFAULT txid_current()
);
CREATE TABLE liveventas_private.memberships (
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    user_id uuid NOT NULL REFERENCES auth.users(id),
    role text NOT NULL CHECK (role IN ('OWNER','SELLER')),
    status text NOT NULL CHECK (status IN ('ACTIVE','INACTIVE')),
    PRIMARY KEY (tenant_id,user_id)
);
CREATE TABLE liveventas_private.plans (
    code text PRIMARY KEY,
    price_minor bigint NOT NULL CHECK (price_minor >= 0),
    max_variants integer NOT NULL CHECK (max_variants >= 0),
    max_orders integer NOT NULL CHECK (max_orders >= 0),
    max_members integer NOT NULL CHECK (max_members >= 0)
);
INSERT INTO liveventas_private.plans VALUES ('FREE',0,20,30,1);
CREATE TABLE liveventas_private.subscriptions (
    tenant_id uuid PRIMARY KEY REFERENCES liveventas_private.tenants(id),
    plan_code text NOT NULL REFERENCES liveventas_private.plans(code),
    status text NOT NULL CHECK (status IN ('ACTIVE','INACTIVE')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE liveventas_private.audit_events (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    event_type text NOT NULL CHECK (length(btrim(event_type)) > 0),
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id)
);
CREATE TABLE liveventas_private.onboarding_requests (
    user_id uuid NOT NULL REFERENCES auth.users(id),
    operation text NOT NULL CHECK (operation='CREATE_TENANT'),
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK (length(request_hash)>0),
    tenant_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id,operation,key),
    FOREIGN KEY (tenant_id,user_id) REFERENCES liveventas_private.memberships(tenant_id,user_id)
);

ALTER TABLE liveventas_private.tenants ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.tenants FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.memberships FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.subscriptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.subscriptions FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.audit_events FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.onboarding_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.onboarding_requests FORCE ROW LEVEL SECURITY;

-- SELECT de membresías solo consulta identidad: evita recursión entre policies.
CREATE POLICY membership_read ON liveventas_private.memberships FOR SELECT TO liveventas_runtime
USING (user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid);
CREATE POLICY tenant_read ON liveventas_private.tenants FOR SELECT TO liveventas_runtime
USING (
    EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=tenants.id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE')
    OR (created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid AND bootstrap_txid=txid_current())
);
CREATE POLICY tenant_create ON liveventas_private.tenants FOR INSERT TO liveventas_runtime
WITH CHECK (created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid);
CREATE POLICY tenant_update ON liveventas_private.tenants FOR UPDATE TO liveventas_runtime
USING (EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=tenants.id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'))
WITH CHECK (EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=tenants.id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE' AND m.role='OWNER'));
CREATE POLICY membership_create ON liveventas_private.memberships FOR INSERT TO liveventas_runtime
WITH CHECK (
    (role='OWNER' AND status='ACTIVE' AND user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
      AND EXISTS (SELECT 1 FROM liveventas_private.tenants t WHERE t.id=memberships.tenant_id AND t.created_by=nullif(current_setting('liveventas.user_id',true),'')::uuid AND t.bootstrap_txid=txid_current()))
    OR (role='SELLER' AND status='ACTIVE' AND EXISTS (SELECT 1 FROM liveventas_private.memberships owner_member WHERE owner_member.tenant_id=memberships.tenant_id AND owner_member.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND owner_member.role='OWNER' AND owner_member.status='ACTIVE'))
);
CREATE POLICY subscription_read ON liveventas_private.subscriptions FOR SELECT TO liveventas_runtime
USING (EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=subscriptions.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY subscription_create ON liveventas_private.subscriptions FOR INSERT TO liveventas_runtime
WITH CHECK (plan_code='FREE' AND status='ACTIVE' AND EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=subscriptions.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.role='OWNER' AND m.status='ACTIVE'));
CREATE POLICY audit_read ON liveventas_private.audit_events FOR SELECT TO liveventas_runtime
USING (EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=audit_events.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY audit_create ON liveventas_private.audit_events FOR INSERT TO liveventas_runtime
WITH CHECK (actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=audit_events.tenant_id AND m.user_id=actor_id AND m.status='ACTIVE'));
CREATE POLICY onboarding_read ON liveventas_private.onboarding_requests FOR SELECT TO liveventas_runtime
USING (user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid);
CREATE POLICY onboarding_create ON liveventas_private.onboarding_requests FOR INSERT TO liveventas_runtime
WITH CHECK (user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND (tenant_id IS NULL OR EXISTS (SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=onboarding_requests.tenant_id AND m.user_id=onboarding_requests.user_id AND m.role='OWNER' AND m.status='ACTIVE')));

REVOKE ALL ON ALL TABLES IN SCHEMA liveventas_private FROM PUBLIC, anon, authenticated;
ALTER DEFAULT PRIVILEGES IN SCHEMA liveventas_private REVOKE ALL ON TABLES FROM PUBLIC, anon, authenticated;
GRANT SELECT ON liveventas_private.tenants, liveventas_private.memberships, liveventas_private.plans, liveventas_private.subscriptions, liveventas_private.audit_events, liveventas_private.onboarding_requests TO liveventas_runtime;
GRANT INSERT(id,name,slug,created_by) ON liveventas_private.tenants TO liveventas_runtime;
GRANT UPDATE(name,timezone,reservation_ttl_minutes) ON liveventas_private.tenants TO liveventas_runtime;
GRANT INSERT ON liveventas_private.memberships, liveventas_private.subscriptions, liveventas_private.audit_events, liveventas_private.onboarding_requests TO liveventas_runtime;
-- Sin UPDATE/DELETE de membresías/auditoría/planes ni edición de bootstrap_txid.
RESET ROLE;
