SET LOCAL ROLE liveventas_migrator;

ALTER TABLE liveventas_private.operator_memberships
    ADD COLUMN factor_id uuid,
    ADD COLUMN access_revision uuid NOT NULL DEFAULT gen_random_uuid();
ALTER TABLE liveventas_private.operator_membership_events ADD COLUMN factor_id uuid;

-- Las membresías históricas requieren aprobar el factor antes del acceso.
CREATE OR REPLACE FUNCTION liveventas_private.is_active_operator()
RETURNS boolean LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog
RETURN EXISTS (
    SELECT 1 FROM liveventas_private.operator_memberships
    WHERE user_id=nullif(current_setting('liveventas.user_id',true),'')::uuid
      AND status='ACTIVE' AND role='OPERATOR' AND factor_id IS NOT NULL
);

RESET ROLE;
