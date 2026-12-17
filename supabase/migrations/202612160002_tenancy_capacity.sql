-- Ampliación T004; no modifica la migración 202612160001 ya aplicada.
SET LOCAL ROLE liveventas_migrator;
CREATE TABLE liveventas_private.member_capacity (
    tenant_id uuid PRIMARY KEY REFERENCES liveventas_private.tenants(id),
    active_members integer NOT NULL CHECK (active_members >= 1)
);
CREATE TABLE liveventas_private.membership_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK (length(request_hash)=64),
    target_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,actor_id,key),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,target_id) REFERENCES liveventas_private.memberships(tenant_id,user_id)
);
RESET ROLE;
-- Backfill administrativo en migración, no consulta privilegiada del caso de uso.
INSERT INTO liveventas_private.member_capacity(tenant_id,active_members)
SELECT tenant_id,count(*)::integer FROM liveventas_private.memberships WHERE status='ACTIVE' GROUP BY tenant_id;
SET LOCAL ROLE liveventas_migrator;
ALTER TABLE liveventas_private.member_capacity ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.member_capacity FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.membership_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.membership_requests FORCE ROW LEVEL SECURITY;
CREATE POLICY capacity_read ON liveventas_private.member_capacity FOR SELECT TO liveventas_runtime
USING (EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=member_capacity.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));
CREATE POLICY capacity_create ON liveventas_private.member_capacity FOR INSERT TO liveventas_runtime
WITH CHECK(active_members=1 AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=member_capacity.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.role='OWNER' AND m.status='ACTIVE'));
CREATE POLICY capacity_update ON liveventas_private.member_capacity FOR UPDATE TO liveventas_runtime
USING (EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=member_capacity.tenant_id AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.role='OWNER' AND m.status='ACTIVE'))
WITH CHECK (EXISTS(SELECT 1 FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code WHERE s.tenant_id=member_capacity.tenant_id AND s.status='ACTIVE' AND active_members<=p.max_members));
CREATE POLICY membership_request_read ON liveventas_private.membership_requests FOR SELECT TO liveventas_runtime
USING(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=membership_requests.tenant_id AND m.user_id=actor_id AND m.role='OWNER' AND m.status='ACTIVE'));
CREATE POLICY membership_request_create ON liveventas_private.membership_requests FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND EXISTS(SELECT 1 FROM liveventas_private.memberships m WHERE m.tenant_id=membership_requests.tenant_id AND m.user_id=actor_id AND m.role='OWNER' AND m.status='ACTIVE'));
REVOKE ALL ON liveventas_private.member_capacity, liveventas_private.membership_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT,INSERT ON liveventas_private.member_capacity,liveventas_private.membership_requests TO liveventas_runtime;
GRANT UPDATE(active_members) ON liveventas_private.member_capacity TO liveventas_runtime;
RESET ROLE;
