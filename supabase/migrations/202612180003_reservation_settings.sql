SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.reservation_settings_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    key uuid NOT NULL,
    previous_ttl_minutes integer NOT NULL CHECK (previous_ttl_minutes > 0),
    ttl_minutes integer NOT NULL CHECK (ttl_minutes > 0),
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id,actor_id,key),
    FOREIGN KEY (tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id)
);
ALTER TABLE liveventas_private.reservation_settings_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.reservation_settings_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY reservation_settings_request_read ON liveventas_private.reservation_settings_requests
FOR SELECT TO liveventas_runtime USING (
    actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=reservation_settings_requests.tenant_id AND m.user_id=actor_id
          AND m.status='ACTIVE' AND m.role='OWNER')
);
CREATE POLICY reservation_settings_request_create ON liveventas_private.reservation_settings_requests
FOR INSERT TO liveventas_runtime WITH CHECK (
    actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=reservation_settings_requests.tenant_id AND m.user_id=actor_id
          AND m.status='ACTIVE' AND m.role='OWNER')
    AND EXISTS (SELECT 1 FROM liveventas_private.tenants t
        WHERE t.id=reservation_settings_requests.tenant_id
          AND t.reservation_ttl_minutes=reservation_settings_requests.ttl_minutes)
);

REVOKE ALL ON liveventas_private.reservation_settings_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.reservation_settings_requests TO liveventas_runtime;
GRANT INSERT(tenant_id,actor_id,key,previous_ttl_minutes,ttl_minutes,request_id)
    ON liveventas_private.reservation_settings_requests TO liveventas_runtime;
RESET ROLE;
