-- The report, its file and the box of the dashboard.
-- signs in
-- /en/reporting/
-- /en/dashboard/
-- /es/dashboard/
-- /en/reporting/missing-hours
-- /es/reporting/missing-hours?all=1
-- /en/reporting/missing-hours?all=x
-- /en/reporting/missing-hours?from=2026-01-05&to=2026-03-01
-- /en/reporting/missing-hours?from=2026-01-05&to=2026-03-01&all=1
-- /en/reporting/missing-hours?from=2025-12-29&to=2026-01-04&all=1
-- /en/reporting/missing-hours?from=2026-02-31&to=2026-03-01
-- /en/reporting/missing-hours?from=2026-03-01&to=2026-01-05
-- /en/reporting/missing-hours?from=2026-01-05
-- /en/reporting/missing-hours?from=2026-07-01&to=2026-07-31
-- /en/reporting/missing-hours/export
-- /es/reporting/missing-hours/export?from=2026-01-05&to=2026-03-01&all=1
-- /en/reporting/missing-hours/export?from=2026-01-05&to=2026-03-01
-- /en/reporting/missing-hours/export?from=x
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (501, 'zoe', 'zoe@example.com', 'x', 'Zoë <b>', 1, '2026-01-05 23:30:00', '["ROLE_ADMIN"]', 'kimai', 0),
  (502, 'api', 'api@example.com', 'x', NULL, 1, NULL, '[]', 'kimai', 1),
  (503, 'gone', 'gone@example.com', 'x', 'Gone 100%', 0, NULL, '[]', 'kimai', 0),
  (504, 'small', 'small@example.com', 'x', 'an "alias", with a comma', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (505, 'new', 'new@example.com', 'x', 'New', 1, NULL, '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (1, 'A');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT id, 1, username = 'lead' FROM kimai2_users WHERE username IN ('worker', 'lead');
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR (user_id = 504 AND name IN ('timezone', 'language'));
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, d.name, d.value FROM kimai2_users u, (
  SELECT 'work_contract_type' AS name, 'day' AS value UNION SELECT 'work_monday', '28800' UNION SELECT 'work_tuesday', '27000' UNION SELECT 'work_friday', '14430') d
WHERE u.username IN ('worker', 'lead', 'boss', 'small', 'zoe', 'gone', 'api');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (504, 'timezone', 'America/New_York'), (504, 'language', 'es'), (504, 'work_start_day', '2026-02-10');
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz)
SELECT u.id, 1, 1, d.day + INTERVAL 9 HOUR, d.day + INTERVAL 16 HOUR + INTERVAL u.id MINUTE, 25200 + u.id * 60, 0, 1, 'UTC', d.day
FROM kimai2_users u, (SELECT DATE('2026-01-01') + INTERVAL seq * 3 DAY AS day FROM seq_0_to_60) d WHERE u.username IN ('worker', 'small', 'lead');
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz)
SELECT u.id, 1, 1, d.day + INTERVAL 9 HOUR, d.day + INTERVAL 13 HOUR + INTERVAL u.id MINUTE, 14400 + u.id * 60, 0, 1, 'UTC', d.day
FROM kimai2_users u, (SELECT CURDATE() - INTERVAL seq * 2 DAY AS day FROM seq_1_to_40) d WHERE u.username IN ('worker', 'small', 'boss');
