-- The example plugin with other settings.
-- signs in
-- /en/admin/example
-- /en/dashboard/
-- /en/admin/system-config/edit/example
-- /en/profile/lead/prefs
DELETE FROM kimai2_ext_example;
INSERT INTO kimai2_ext_example (id, name, records, other) VALUES (1, 'First', '1,2', ''), (2, 'Second', '3', '4');
REPLACE INTO kimai2_configuration (name, value) VALUES ('example.greeting', 'Hi & <hello>'), ('example.limit', '1'), ('example.note', '0');
REPLACE INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'example_mood', 'so <so>' FROM kimai2_users WHERE username = 'lead';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'view_example', name = 'ROLE_USER' FROM kimai2_roles WHERE name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
