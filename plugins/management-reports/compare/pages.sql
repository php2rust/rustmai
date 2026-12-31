-- The three reports and their files.
-- signs in
-- /en/reporting/
-- /es/reporting/
-- /en/reporting/management/summary
-- /es/reporting/management/summary
-- /en/reporting/management/summary?from=2026-03-01&to=2026-06-30
-- /de/reporting/management/summary?from=2026-01-01&to=2026-12-31&top=5
-- /ar/reporting/management/summary?from=2026-01-01&to=2026-12-31&top=99
-- /en/reporting/management/summary?from=2026-01-01&to=2026-12-31&top=x&users[]=2&users[]=504&customers[]=1
-- /en/reporting/management/summary?from=2026-01-01&to=2026-12-31&users=2&projects[]=1&projects[]=1&activities[]=2
-- /en/reporting/management/summary?from=2026-01-01&to=2026-12-31&users[]=1&users[]=9999&users[]=-2&customers[]=a
-- /en/reporting/management/summary?from=2026-02-31
-- /en/reporting/management/summary?from=2026-06-01&to=2026-03-01
-- /en/reporting/management/summary?to=2026-03-15
-- /en/reporting/management/summary?from=2026-03-15&to=2026-03-15
-- /en/reporting/management/summary?from[]=2026-03-15
-- /en/reporting/management/summary?from=2020-01-01&to=2020-02-01
-- /en/reporting/management/summary/export
-- /es/reporting/management/summary/export?from=2026-01-01&to=2026-12-31
-- /en/reporting/management/summary/export?from=2026-01-01&to=2026-12-31&users[]=2&activities[]=1
-- /en/reporting/management/summary/export?from=2020-01-01&to=2020-02-01
-- /en/reporting/management/contracts
-- /es/reporting/management/contracts
-- /en/reporting/management/contracts/export
-- /es/reporting/management/contracts/export
-- /en/reporting/management/inactive-customers
-- /es/reporting/management/inactive-customers?days=30
-- /en/reporting/management/inactive-customers?days=180
-- /en/reporting/management/inactive-customers?days=31
-- /en/reporting/management/inactive-customers?days=x
-- /en/reporting/management/inactive-customers/export
-- /es/reporting/management/inactive-customers/export?days=30
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (501, 'zoe', 'zoe@example.com', 'x', 'Zoë <b>', 1, '2026-01-05 23:30:00', '["ROLE_ADMIN"]', 'kimai', 0),
  (502, 'api', 'api@example.com', 'x', NULL, 1, NULL, '[]', 'kimai', 1),
  (503, 'gone', 'gone@example.com', 'x', 'Gone 100%', 0, NULL, '[]', 'kimai', 0),
  (504, 'small', 'small@example.com', 'x', '  an "alias", with a comma', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (505, 'new', 'new@example.com', 'x', '10', 1, NULL, '[]', 'kimai', 0),
  (506, 'old', 'old@example.com', 'x', '9', 1, NULL, '[]', 'kimai', 0),
  (507, 'other', 'other@example.com', 'x', 'Other', 1, NULL, '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (1, 'A'), (2, 'B');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT id, 1, username = 'lead' FROM kimai2_users WHERE username IN ('worker', 'lead', 'gone');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (507, 2, 0);
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR (user_id = 3 AND name = 'locale');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (3, 'locale', 'de');
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, d.name, d.value FROM kimai2_users u, (
  SELECT 'work_contract_type' AS name, 'day' AS value UNION SELECT 'work_monday', '28800' UNION SELECT 'work_tuesday', '27000' UNION SELECT 'work_friday', '14430') d
WHERE u.username IN ('worker', 'lead', 'boss', 'small', 'zoe', 'gone', 'api');
UPDATE kimai2_user_preferences SET value = 'week' WHERE user_id = 504 AND name = 'work_contract_type';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (505, 'work_monday', '3600'), (506, 'work_monday', '3600'), (506, 'work_contract_type', 'other'), (507, 'work_contract_type', 'none');
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, billable) VALUES
  (601, 'Never', 1, 'DE', 'EUR', 'UTC', 1), (602, 'Also "never"', 1, 'DE', 'EUR', 'UTC', 1), (603, 'Hidden', 0, 'DE', 'EUR', 'UTC', 1),
  (604, 'Long ago', 1, 'DE', 'EUR', 'UTC', 1), (605, 'Fifty days', 1, 'DE', 'EUR', 'UTC', 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) SELECT id, id, CONCAT('Project ', id), 1, 0, 0, 1, 1 FROM kimai2_customers WHERE id >= 603;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz, description) VALUES
  (504, 1, 604, '2024-02-29 23:00:00', '2024-03-01 01:00:00', 7200, 0, 1, 'UTC', '2024-02-29', NULL),
  (504, 2, 605, NOW() - INTERVAL 50 DAY, NOW() - INTERVAL 50 DAY + INTERVAL 10 MINUTE, 600, 0, 0, 'UTC', CURDATE() - INTERVAL 50 DAY, ' a\\"b, c\n'),
  (504, 2, 605, NOW() - INTERVAL 5 DAY, NULL, NULL, 0, 0, 'UTC', CURDATE() - INTERVAL 5 DAY, 'Runs'),
  (503, 2, 1, '2026-04-04 08:00:00', '2026-04-04 08:01:01', 61, 0, 1, 'UTC', '2026-04-04', '=1+1'),
  (507, 1, 1, '2026-04-05 08:00:00', '2026-04-05 12:20:00', 15600, 0, 1, 'UTC', '2026-04-05', 'Two\nlines');
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz)
SELECT u.id, 1, 1, d.day + INTERVAL 9 HOUR, d.day + INTERVAL 13 HOUR + INTERVAL u.id MINUTE, 14400 + u.id * 60, 0, u.id > 3, 'UTC', d.day
FROM kimai2_users u, (SELECT CURDATE() - INTERVAL seq * 2 DAY AS day FROM seq_1_to_20) d WHERE u.username IN ('worker', 'small', 'boss');
