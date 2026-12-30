-- Activities of teams, a default search, and members who can see
-- activities.
-- /en/admin/activity/
-- /en/admin/activity/?visibility=3
-- /en/admin/activity/?performSearch=1
-- /en/admin/activity/?globalsOnly=1
-- /en/admin/activity/?searchTerm=team&visibility=3&projects[]=1
-- /en/admin/activity/1/details
-- /en/admin/activity/2/details
-- /en/admin/activity/3/details
-- /en/admin/activity/101/details
-- /en/admin/activity/102/details
-- /en/admin/activity/103/details
-- /en/admin/activity/104/details
-- /en/admin/activity/105/details
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, t.id = 1 AND u.username = 'lead' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id < 3;
INSERT INTO kimai2_activities (id, project_id, name, comment, visible, time_budget, budget, billable, created_at)
SELECT 100 + seq, IF(seq % 3, 1, NULL), CONCAT('Team activity ', seq), 'Note', seq <> 4, 3600, 50, 1, '2026-01-05 08:00:00' FROM seq_1_to_8;
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (1, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (101, 1), (102, 2), (103, 3), (104, 1), (106, 1);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_team_activity' AS name UNION SELECT 'time_team_activity' UNION SELECT 'edit_team_activity'
  UNION SELECT 'permissions_teamlead_activity' UNION SELECT 'budget_teamlead_activity' UNION SELECT 'view_team_project'
) p WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'search-default', 'ActivityQuery', '{"searchTerm":"activity","visibility":"1","size":"25","order":"DESC","orderBy":"name","globalsOnly":"0","old":"x"}'
FROM kimai2_users WHERE username IN ('worker', 'boss');
