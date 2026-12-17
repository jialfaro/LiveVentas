-- Inicio/cierre de transmisiones. Las transacciones se orquestan en Rust.
SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.live_sessions (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL REFERENCES liveventas_private.tenants(id),
    channel text NOT NULL CHECK(channel IN ('TIKTOK','INSTAGRAM','WHATSAPP')),
    label text NOT NULL CHECK(label=btrim(label) AND length(label) BETWEEN 1 AND 120 AND label !~ '[[:cntrl:]]'),
    started_by uuid NOT NULL,
    started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    closed_by uuid,
    closed_at timestamptz,
    UNIQUE(tenant_id,id),
    FOREIGN KEY(tenant_id,started_by) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,closed_by) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    CHECK((closed_at IS NULL)=(closed_by IS NULL)),
    CHECK(closed_at>=started_at)
);
CREATE INDEX live_sessions_tenant_page ON liveventas_private.live_sessions(tenant_id,id);
CREATE INDEX live_sessions_open_page ON liveventas_private.live_sessions(tenant_id,id) WHERE closed_at IS NULL;

CREATE TABLE liveventas_private.live_requests (
    tenant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    operation text NOT NULL CHECK(operation IN ('START_LIVE','CLOSE_LIVE')),
    key uuid NOT NULL,
    request_hash text NOT NULL CHECK(request_hash COLLATE "C" ~ '^[0-9a-f]{64}$'),
    session_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,actor_id,operation,key),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,session_id) REFERENCES liveventas_private.live_sessions(tenant_id,id)
);

ALTER TABLE liveventas_private.live_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.live_sessions FORCE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.live_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.live_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY live_sessions_read ON liveventas_private.live_sessions FOR SELECT TO liveventas_runtime
USING(EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_sessions.tenant_id
      AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'));

CREATE POLICY live_sessions_create ON liveventas_private.live_sessions FOR INSERT TO liveventas_runtime
WITH CHECK(closed_at IS NULL AND closed_by IS NULL
    AND started_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_sessions.tenant_id AND m.user_id=live_sessions.started_by AND m.status='ACTIVE'));

CREATE POLICY live_sessions_close ON liveventas_private.live_sessions FOR UPDATE TO liveventas_runtime
USING(closed_at IS NULL AND EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_sessions.tenant_id
      AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid AND m.status='ACTIVE'))
WITH CHECK(closed_at IS NOT NULL
    AND closed_by=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_sessions.tenant_id AND m.user_id=live_sessions.closed_by AND m.status='ACTIVE'));

CREATE POLICY live_requests_read ON liveventas_private.live_requests FOR SELECT TO liveventas_runtime
USING(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_requests.tenant_id AND m.user_id=live_requests.actor_id AND m.status='ACTIVE'));

CREATE POLICY live_requests_create ON liveventas_private.live_requests FOR INSERT TO liveventas_runtime
WITH CHECK(actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS(SELECT 1 FROM liveventas_private.memberships m
    WHERE m.tenant_id=live_requests.tenant_id AND m.user_id=live_requests.actor_id AND m.status='ACTIVE')
    AND EXISTS(SELECT 1 FROM liveventas_private.live_sessions s
    WHERE s.tenant_id=live_requests.tenant_id AND s.id=live_requests.session_id
      AND ((live_requests.operation='START_LIVE' AND s.started_by=live_requests.actor_id)
        OR (live_requests.operation='CLOSE_LIVE' AND s.closed_by=live_requests.actor_id))));

REVOKE ALL ON liveventas_private.live_sessions,liveventas_private.live_requests FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.live_sessions,liveventas_private.live_requests TO liveventas_runtime;
GRANT INSERT(id,tenant_id,channel,label,started_by), UPDATE(closed_by,closed_at) ON liveventas_private.live_sessions TO liveventas_runtime;
GRANT INSERT(tenant_id,actor_id,operation,key,request_hash,session_id) ON liveventas_private.live_requests TO liveventas_runtime;
RESET ROLE;
