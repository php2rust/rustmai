-- No bar.
-- signs in
-- /en/about

INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timer_bar_enabled', '0');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'create_own_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'create_own_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';
