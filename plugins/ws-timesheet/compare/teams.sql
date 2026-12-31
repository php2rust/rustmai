-- The same with teams, a user in New York whose week starts on a Sunday, and a
-- user without one of the rights.
-- signs in
-- /en/time-editor/
-- /en/time-editor/?user=2&date=2026-03-04
-- /en/time-editor/?user=2&date=2026-03-08
-- /en/time-editor/?user=2&date=2026-11-01&view=day
-- /en/time-editor/?user=3&date=2026-03-05&view=month
-- /en/time-editor/entries?user=2&date=2026-03-04&view=month
-- /en/timesheet/
-- /en/timesheet/create
-- /en/quick_entry/?date=2026-03-04&user=2
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 2), (1, 1);
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'timezone' AS name, 'America/New_York' AS value UNION SELECT 'first_weekday', 'sunday' UNION SELECT 'locale', 'en_US'
) p WHERE u.username = 'worker';
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, permission, 0 FROM kimai2_roles, (
  SELECT 'create_other_timesheet' AS permission UNION SELECT 'edit_billable_other_timesheet'
) p WHERE name = 'ROLE_TEAMLEAD';
