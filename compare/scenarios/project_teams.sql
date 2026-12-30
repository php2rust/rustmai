-- Projects and activities of teams, a default search, and members who can
-- see projects.
-- /en/admin/project/
-- /en/admin/project/?visibility=3
-- /en/admin/project/?performSearch=1
-- /en/admin/project/?searchTerm=Website&visibility=3
-- /en/admin/project/1/details
-- /en/admin/project/2/details
-- /en/admin/project/101/details
-- /en/admin/project/102/details
-- /en/admin/project/1/activities/1
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, t.id = 1 AND u.username = 'lead' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id < 3;
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, billable, global_activities, created_at)
SELECT 100 + seq, 1 + seq % 2, CONCAT('Team project ', seq), 1, 3600, 50, 1, 1, '2026-01-05 08:00:00' FROM seq_1_to_4;
INSERT INTO kimai2_activities (id, project_id, name, comment, visible, time_budget, budget, billable, created_at)
SELECT 100 + seq, 1, CONCAT('Team activity ', seq), 'Note', seq <> 4, 0, 0, 1, '2026-01-05 08:00:00' FROM seq_1_to_8;
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (1, 2), (2, 2), (101, 1), (102, 3);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (101, 1), (102, 2), (103, 3);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_team_project' AS name UNION SELECT 'time_team_project' UNION SELECT 'edit_team_project'
  UNION SELECT 'permissions_teamlead_project' UNION SELECT 'view_team_activity' UNION SELECT 'edit_teamlead_activity'
  UNION SELECT 'permissions_team_activity' UNION SELECT 'create_activity'
) p WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'search-default', 'ProjectQuery', '{"searchTerm":"project","visibility":"1","size":"25","order":"DESC","orderBy":"name","old":"x"}'
FROM kimai2_users WHERE username IN ('worker', 'boss');
