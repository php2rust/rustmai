-- The accounts, the teams and the templates for `console.py`.
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
SET @boss = (SELECT id FROM kimai2_users WHERE username = 'boss');
INSERT INTO kimai2_users (id, username, email, password, enabled, roles, auth) VALUES
  (901, 'off', 'off@example.test', '', 0, '[]', 'kimai'),
  (902, 'ldap', 'ldap@example.test', '', 1, '[]', 'ldap');
INSERT INTO kimai2_teams (id, name) VALUES (901, 'Console');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (@lead, 901, 1);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (@boss, 'export_decimal', '1');
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'Stored', 'csv', 'de', '["date", "user.name", "duration", "rate", "customer.name"]', '{"separator": ";"}'),
  (902, 'Stored PDF', 'pdf', 'en', '["date", "user.name", "duration", "rate", "customer.name"]', '{"orientation": "landscape", "summary_columns": ["duration", "rate"]}');
-- A second user whose record runs.
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, timezone, date_tz, rate, hourly_rate, exported, billable, category)
SELECT 991, @lead, activity_id, project_id, '2026-05-01 07:03:00', 'Europe/Berlin', '2026-05-01', 0, 60, 0, 1, 'work' FROM kimai2_timesheet WHERE end_time IS NULL LIMIT 1;
