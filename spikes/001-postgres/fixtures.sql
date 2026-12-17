-- Solo fixtures sintéticas locales. No parte de migraciones productivas.
INSERT INTO auth.users(id, raw_app_meta_data) VALUES
('10000000-0000-4000-8000-000000000001','{"liveventas_fixture":true}'),
('10000000-0000-4000-8000-000000000002','{"liveventas_fixture":true}'),
('10000000-0000-4000-8000-000000000003','{"liveventas_fixture":true}'),
('10000000-0000-4000-8000-000000000004','{"liveventas_fixture":true}') ON CONFLICT DO NOTHING;
-- Solo usuarios marcados como fixtures; GoTrue busca también la audiencia.
UPDATE auth.users SET aud='authenticated', role='authenticated',
instance_id='00000000-0000-0000-0000-000000000000',
confirmation_token=coalesce(confirmation_token,''), recovery_token=coalesce(recovery_token,''),
email_change_token_current=coalesce(email_change_token_current,''), email_change_token_new=coalesce(email_change_token_new,''),
email_change=coalesce(email_change,''), reauthentication_token=coalesce(reauthentication_token,''),
phone_change=coalesce(phone_change,''), phone_change_token=coalesce(phone_change_token,''),
created_at=coalesce(created_at,now()), updated_at=now()
WHERE id IN ('10000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000003','10000000-0000-4000-8000-000000000004')
AND raw_app_meta_data->>'liveventas_fixture'='true';
INSERT INTO liveventas_private.tenants(id,name,slug,created_by) VALUES
('20000000-0000-4000-8000-000000000001','Fixture A','fixture-a','10000000-0000-4000-8000-000000000001'),
('20000000-0000-4000-8000-000000000002','Fixture B','fixture-b','10000000-0000-4000-8000-000000000002'),
('20000000-0000-4000-8000-000000000003','Fixture creador inactivo','fixture-inactive','10000000-0000-4000-8000-000000000004') ON CONFLICT DO NOTHING;
INSERT INTO liveventas_private.memberships VALUES
('20000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000001','OWNER','ACTIVE'),
('20000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000002','OWNER','ACTIVE'),
('20000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000003','SELLER','ACTIVE'),
('20000000-0000-4000-8000-000000000001','10000000-0000-4000-8000-000000000004','OWNER','INACTIVE'),
('20000000-0000-4000-8000-000000000003','10000000-0000-4000-8000-000000000004','OWNER','INACTIVE') ON CONFLICT DO NOTHING;
INSERT INTO liveventas_private.plans VALUES ('PRO',4900,500,1000,3) ON CONFLICT DO NOTHING;
INSERT INTO liveventas_private.subscriptions(tenant_id,plan_code,status) VALUES
('20000000-0000-4000-8000-000000000001','PRO','ACTIVE'),
('20000000-0000-4000-8000-000000000002','FREE','ACTIVE') ON CONFLICT DO NOTHING;
