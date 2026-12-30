-- Rows whose project or activity the user cannot select, locked and approved
-- days, and users without a permission.
-- /en/quick_entry/?date=2026-05-13
-- /en/quick_entry/?date=2026-05-13&user=2
-- /en/quick_entry/?date=2026-04-08
-- /en/quick_entry/?date=2026-04-08&user=2
-- /en/quick_entry/?date=2026-03-04
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 2), (1, 1);
UPDATE kimai2_projects SET locked_until = '2026-04-10' WHERE id = 1;
INSERT INTO kimai2_working_times (user_id, approved_by, date, expected, actual, approved_at)
SELECT id, NULL, '2026-03-08', 0, 0, '2026-04-01 10:00:00' FROM kimai2_users WHERE username IN ('worker', 'lead');
INSERT INTO kimai2_working_times (user_id, approved_by, date, expected, actual, approved_at)
SELECT id, NULL, '2026-05-30', 0, 0, NULL FROM kimai2_users WHERE username = 'worker';
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, IF(name = 'ROLE_TEAMLEAD', 'view_other_timesheet', 'create_own_timesheet'), 0 FROM kimai2_roles
WHERE name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
