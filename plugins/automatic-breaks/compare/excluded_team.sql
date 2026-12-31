-- The rules leave out the team of the user.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 1, 0);
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.break_time_active', '1'),
  ('automatic_breaks.policy', '{"rules": [{"threshold": 21600, "break": 1800, "mode": "fixed"}, {"threshold": 32400, "break": 2700, "mode": "fixed"}], "enabled": true, "maximumWork": 36000, "resetGap": 900, "workdayGap": 39600, "excludedTeams": [1]}');
-- Another open record stops the plugin.
DELETE FROM kimai2_timesheet WHERE id = 190;
INSERT INTO kimai2_timesheet (id, `user`, activity_id, project_id, start_time, end_time, duration, break, timezone, rate, internal_rate, hourly_rate, billable, category, date_tz, exported, modified_at) VALUES
  (901, 2, 1, 1, '2026-07-07 08:00:00', '2026-07-07 10:00:00', 7200, 0, 'UTC', 0, 0, 0, 1, 'work', '2026-07-07', 0, '2026-07-07 10:00:00'),
  (902, 2, 1, 1, '2026-07-07 10:00:00', '2026-07-07 13:00:00', 10800, 0, 'UTC', 0, 0, 0, 1, 'work', '2026-07-07', 0, '2026-07-07 13:00:00'),
  (903, 2, 1, 1, '2026-07-14 08:00:00', '2026-07-14 16:00:00', 27000, 1800, 'UTC', 0, 0, 0, 1, 'work', '2026-07-14', 0, '2026-07-14 16:00:00'),
  (904, 2, 1, 1, '2026-07-15 08:00:00', '2026-07-15 16:00:00', 28800, 0, 'UTC', 0, 0, 0, 1, 'work', '2026-07-15', 0, '2026-07-15 16:00:00'),
  (905, 2, 1, 1, '2026-07-16 08:00:00', NULL, 0, 0, 'UTC', 0, 0, 0, 1, 'work', '2026-07-16', 0, '2026-07-16 08:00:00');
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES
  (903, 'automatic_breaks_original', '0', 0),
  (903, 'automatic_breaks_added', '30', 1),
  (903, 'automatic_breaks_status', 'ok', 0),
  (904, 'automatic_breaks_status', 'ok', 0),
  (904, 'automatic_breaks_review', '', 1);
