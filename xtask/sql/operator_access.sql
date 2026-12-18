SET LOCAL lock_timeout='5s';
SET LOCAL statement_timeout='10s';
SELECT pg_advisory_xact_lock(hashtextextended('operator-access:' || :'operator_user',0));
WITH membership AS (
    INSERT INTO liveventas_private.operator_memberships(user_id,role,status,factor_id)
    SELECT u.id,'OPERATOR',:'operator_status',f.id FROM auth.users u
    LEFT JOIN auth.mfa_factors f ON f.user_id=u.id AND f.id=nullif(:'operator_factor','')::uuid
      AND f.factor_type='totp' AND f.status='verified'
    WHERE u.id=:'operator_user'::uuid AND (
        (:'operator_status'='ACTIVE' AND f.id IS NOT NULL AND (
            (u.email LIKE '%@example.test' AND u.email_confirmed_at IS NOT NULL)
            OR u.raw_app_meta_data->>'liveventas_fixture'='true'
        ))
        OR (:'operator_status'='INACTIVE' AND EXISTS (
            SELECT 1 FROM liveventas_private.operator_memberships WHERE user_id=u.id
        ))
    )
    ON CONFLICT (user_id) DO UPDATE
    SET status=excluded.status,factor_id=excluded.factor_id,access_revision=gen_random_uuid()
    WHERE operator_memberships.status<>excluded.status
       OR operator_memberships.factor_id IS DISTINCT FROM excluded.factor_id
    RETURNING user_id,status,factor_id
), audit AS (
    INSERT INTO liveventas_private.operator_membership_events(user_id,status,factor_id)
    SELECT user_id,status,factor_id FROM membership RETURNING id
)
SELECT count(*) FROM audit;
