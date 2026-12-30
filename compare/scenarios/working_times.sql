-- The working times of a year. A team lead can see other users.
-- /en/contract
-- /en/contract?date=2026-01-01
-- /de/contract?date=2025-01-01
-- /en/contract?date=2024-06-15
-- /en/contract?date=nothing
-- /en/contract?user=3&date=2026-01-01
-- /en/contract?user=501&date=2026-01-01
-- /ja/contract?user=501&date=2025-01-01
-- /en/contract?user=501&date=2024-01-01
-- /en/contract?user=501&date=2027-01-01
-- /en/contract?user=502&date=2026-01-01
-- /en/contract?user=503&date=2026-01-01
-- /en/contract?user=504&date=2026-01-01
-- /ar/contract?user=504
-- /en/contract?user=9999
-- /en/contract?user=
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
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (501, 'work_start_day', '2024-03-10'), (501, 'hourly_rate', '45'), (501, 'internal_rate', '30.5'), (502, 'work_start_day', 'nothing');
UPDATE kimai2_users_teams SET team_id = 4 WHERE user_id = 503 AND team_id = 3;
UPDATE kimai2_users SET account = 'W-2', title = 'Writer' WHERE username = 'worker';
INSERT INTO kimai2_timesheet (id, `user`, activity_id, project_id, start_time, end_time, duration, rate, internal_rate, billable, timezone, date_tz)
SELECT 400 + n.seq, IF(n.seq % 2, 501, 503), t.activity_id, t.project_id, t.start_time - INTERVAL n.seq * 40 DAY, t.start_time - INTERVAL n.seq * 40 DAY + INTERVAL 90 MINUTE, 5400, 30, 20, n.seq % 3 <> 0, 'UTC', DATE(t.start_time - INTERVAL n.seq * 40 DAY) FROM kimai2_timesheet t, seq_1_to_12 n WHERE t.id = 1;
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'view_user' AS name UNION SELECT 'view_other_profile' UNION SELECT 'edit_other_profile' UNION SELECT 'roles_other_profile' UNION SELECT 'password_other_profile' UNION SELECT 'teams_other_profile' UNION SELECT 'preferences_other_profile' UNION SELECT 'hourly-rate_other_profile' UNION SELECT 'supervisor_other_profile' UNION SELECT 'contract_other_profile' UNION SELECT 'hours_other_profile' UNION SELECT 'hours_own_profile') p WHERE r.name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (501, 'work_contract_type', 'day'), (501, 'work_monday', '28800'), (501, 'work_tuesday', '27000'), (501, 'work_friday', NULL), (501, 'holidays', '25.5');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (502, 'work_contract_type', 'week'), (503, 'work_contract_type', NULL), (502, 'work_monday', 'nothing'), (503, 'work_monday', '-60'), (503, 'work_tuesday', '90061');
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (SELECT 'work_wednesday' AS name, '14400' AS value UNION SELECT 'work_sunday', '3600') p WHERE u.id = 501;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (504, 'work_contract_type', 'day'), (504, 'work_monday', '3600'), (504, 'work_start_day', '2026-02-10'), (504, 'work_last_day', '2026-04-20');
INSERT INTO kimai2_working_times (user_id, date, expected, actual, approved_by, approved_at)
SELECT 501, DATE('2026-01-01') + INTERVAL seq DAY, IF(seq % 7 = 3, 0, 28800), seq * 1000, IF(seq < 31, 3, NULL), IF(seq < 45, '2026-02-03 23:30:00', NULL) FROM seq_0_to_50;
INSERT INTO kimai2_working_times (user_id, date, expected, actual, approved_by, approved_at)
SELECT 501, DATE('2025-12-01') + INTERVAL seq DAY, 3600, 7200, NULL, '2026-01-03 10:00:00' FROM seq_0_to_30;
INSERT INTO kimai2_working_times (user_id, date, expected, actual, approved_by, approved_at) VALUES (501, '2024-02-29', 60, 0, 501, '2024-03-01 00:00:00'), (504, '2027-01-01', 0, 60, NULL, NULL);
