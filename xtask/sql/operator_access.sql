SELECT pg_advisory_xact_lock(hashtextextended('operator-access:' || :'operator_user',0));
WITH membership AS (
    INSERT INTO liveventas_private.operator_memberships(user_id,role,status)
    SELECT id,'OPERATOR',:'operator_status' FROM auth.users
    WHERE id=:'operator_user'::uuid AND (
        (:'operator_status'='ACTIVE' AND (
            (email LIKE '%@example.test' AND email_confirmed_at IS NOT NULL)
            OR raw_app_meta_data->>'liveventas_fixture'='true'
        ))
        OR (:'operator_status'='INACTIVE' AND EXISTS (
            SELECT 1 FROM liveventas_private.operator_memberships WHERE user_id=auth.users.id
        ))
    )
    ON CONFLICT (user_id) DO UPDATE SET status=excluded.status
    WHERE operator_memberships.status<>excluded.status
    RETURNING user_id,status
), audit AS (
    INSERT INTO liveventas_private.operator_membership_events(user_id,status)
    SELECT user_id,status FROM membership RETURNING id
)
SELECT count(*) FROM audit;
