-- Default values for users in the system configuration, and pictures from an address.
-- signs in
-- /en/admin/user/
-- /en/admin/user/?size=100&visibility=3
-- /en/admin/user/create
-- /en/timesheet/
-- /en/timesheet/create
-- /en/calendar/
-- /en/dashboard/
-- /de/admin/user/
INSERT INTO kimai2_configuration (name, value) VALUES ('theme.avatar_url', '1'), ('user.password_strength', '3'),
  ('defaults.user.language', 'de'), ('defaults.user.locale', 'de_AT'), ('defaults.user.timezone', 'Asia/Tokyo'), ('defaults.user.theme', 'dark'),
  ('defaults.customer.currency', 'CHF');
INSERT INTO kimai2_users (id, username, email, password, alias, title, enabled, registration_date, last_login, roles, auth, account, color, system_account, avatar) VALUES
  (501, 'zoe', 'zoe@example.com', 'x', 'Zoë <b>', 'Chief', 1, '2026-01-05 23:30:00', '2026-02-05 23:30:00', '["ROLE_ADMIN","WRITERS"]', 'kimai', 'A-17', '#ff0000', 0, NULL),
  (502, 'api', 'api@example.com', 'x', '0', NULL, 1, NULL, NULL, '["ROLE_TEAMLEAD"]', 'kimai', NULL, NULL, 1, 'https://example.com/a.png'),
  (503, 'gone', 'gone@example.com', 'x', 'Gone 100%', '', 0, '2026-01-05 23:30:00', NULL, '["WRITERS"]', 'saml', NULL, NULL, 0, NULL),
  (504, 'small/name', 'small@example.com', 'x', '東京', NULL, 1, '2026-01-05 23:30:00', '2026-07-05 23:30:00', '["ROLE_USER"]', 'ldap', NULL, '#d2d6de', 0, NULL);
INSERT INTO kimai2_users (id, username, email, password, enabled, registration_date, roles, auth, system_account)
SELECT 600 + seq, CONCAT('user', seq), CONCAT('user', seq, '@example.com'), 'x', seq % 5 <> 0, '2026-01-05 10:00:00', '[]', 'kimai', 0 FROM seq_1_to_60;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (501, 'timezone', 'Asia/Tokyo'), (501, 'language', 'de'),
  (504, 'timezone', 'America/New_York'), (504, 'hourly_rate', '12.5'), (503, 'hourly_rate', NULL);
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL), (4, 'D', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id < 3 FROM kimai2_users u, kimai2_teams t WHERE u.username IN ('worker', 'lead', 'zoe', 'gone') AND t.id < 4;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD'), ('WRITERS');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'view_user' AS name UNION SELECT 'delete_user' UNION SELECT 'view_other_profile' UNION SELECT 'edit_other_profile' UNION SELECT 'roles_other_profile') p WHERE r.name = 'ROLE_TEAMLEAD';
