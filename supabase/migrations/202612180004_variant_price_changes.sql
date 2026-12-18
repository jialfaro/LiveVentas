-- Conserva el precio inicial en variants y el vigente en el último cambio auditado.
SET LOCAL ROLE liveventas_migrator;

CREATE TABLE liveventas_private.variant_price_changes (
    tenant_id uuid NOT NULL,
    variant_id uuid NOT NULL,
    actor_id uuid NOT NULL,
    key uuid NOT NULL,
    request_id uuid NOT NULL UNIQUE REFERENCES liveventas_private.audit_events(id),
    revision bigint NOT NULL CHECK(revision>=1),
    previous_revision bigint GENERATED ALWAYS AS
        (CASE WHEN revision>1 THEN revision-1 END) STORED,
    previous_price_minor bigint NOT NULL CHECK(previous_price_minor>=0),
    price_minor bigint NOT NULL CHECK(price_minor>=0 AND price_minor<>previous_price_minor),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(tenant_id,variant_id,revision),
    UNIQUE(tenant_id,actor_id,key),
    UNIQUE(tenant_id,variant_id,revision,price_minor),
    FOREIGN KEY(tenant_id,variant_id) REFERENCES liveventas_private.variants(tenant_id,id),
    FOREIGN KEY(tenant_id,actor_id) REFERENCES liveventas_private.memberships(tenant_id,user_id),
    FOREIGN KEY(tenant_id,variant_id,previous_revision,previous_price_minor)
        REFERENCES liveventas_private.variant_price_changes(tenant_id,variant_id,revision,price_minor)
);

ALTER TABLE liveventas_private.variant_price_changes ENABLE ROW LEVEL SECURITY;
ALTER TABLE liveventas_private.variant_price_changes FORCE ROW LEVEL SECURITY;

CREATE POLICY price_changes_read ON liveventas_private.variant_price_changes
FOR SELECT TO liveventas_runtime USING (
    EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=variant_price_changes.tenant_id
          AND m.user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
          AND m.status='ACTIVE')
);

CREATE POLICY price_changes_create ON liveventas_private.variant_price_changes
FOR INSERT TO liveventas_runtime WITH CHECK (
    actor_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
    AND EXISTS (SELECT 1 FROM liveventas_private.memberships m
        WHERE m.tenant_id=variant_price_changes.tenant_id
          AND m.user_id=variant_price_changes.actor_id
          AND m.role='OWNER' AND m.status='ACTIVE')
    AND EXISTS (SELECT 1 FROM liveventas_private.audit_events a
        WHERE a.id=variant_price_changes.request_id AND a.request_id=a.id
          AND a.tenant_id=variant_price_changes.tenant_id
          AND a.actor_id=variant_price_changes.actor_id AND a.event_type='SET_VARIANT_PRICE')
    AND (revision>1 OR EXISTS (SELECT 1 FROM liveventas_private.variants v
        WHERE v.tenant_id=variant_price_changes.tenant_id AND v.id=variant_price_changes.variant_id
          AND v.price_minor=variant_price_changes.previous_price_minor))
);

REVOKE ALL ON liveventas_private.variant_price_changes FROM PUBLIC,anon,authenticated;
GRANT SELECT ON liveventas_private.variant_price_changes TO liveventas_runtime;
GRANT INSERT(tenant_id,variant_id,actor_id,key,request_id,revision,previous_price_minor,price_minor)
    ON liveventas_private.variant_price_changes TO liveventas_runtime;
RESET ROLE;
