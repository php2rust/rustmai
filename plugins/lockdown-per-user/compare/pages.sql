-- The administrator and a user have an own period.
-- signs in
-- /en/timesheet/?size=150
-- /en/profile/worker/prefs
-- /de/profile/boss/prefs
-- /en/admin/system-config/edit/lockdown_period
DELETE FROM kimai2_user_preferences WHERE name LIKE 'lockdown%';
DELETE FROM kimai2_configuration WHERE name LIKE 'timesheet.rules.lockdown%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of april 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of april 2026 23:59:59');
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'lockdown_period_start' AS name, 'first day of march 2026 00:00:00' AS value UNION
  SELECT 'lockdown_period_end', 'last day of march 2026 23:59:59' UNION
  SELECT 'lockdown_period_timezone', 'America/New_York' UNION
  SELECT 'lockdown_grace_period', '+10 days'
) p WHERE u.username IN ('worker', 'boss');
-- Only the begin is there.
-- signs in
-- /en/timesheet/?size=150
-- /en/profile/worker/prefs
DELETE FROM kimai2_user_preferences WHERE name LIKE 'lockdown%';
DELETE FROM kimai2_configuration WHERE name LIKE 'timesheet.rules.lockdown%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of april 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of april 2026 23:59:59');
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'lockdown_period_start' AS name, 'first day of march 2026 00:00:00' AS value
) p WHERE u.username IN ('worker', 'boss');
-- Dates that are not valid.
-- signs in
-- /en/timesheet/?size=150
-- /en/profile/worker/prefs
DELETE FROM kimai2_user_preferences WHERE name LIKE 'lockdown%';
DELETE FROM kimai2_configuration WHERE name LIKE 'timesheet.rules.lockdown%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of april 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of april 2026 23:59:59');
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'lockdown_period_start' AS name, '2026-03-01' AS value UNION
  SELECT 'lockdown_period_end', 'nothing'
) p WHERE u.username IN ('worker');
