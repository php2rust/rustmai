-- Teams with members, customers, projects and activities.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'Team A', '#112233'), (2, 'Team B', NULL), (3, 'Team C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id < 3 FROM kimai2_users u, kimai2_teams t WHERE u.username IN ('worker', 'lead');
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (2, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, billable, global_activities, created_at, timezone, start, end)
VALUES (4, 1, 'Second', 1, 0, 0, 1, 1, '2026-01-05 08:00:00', 'America/New_York', '2026-03-01 05:00:00', '2099-04-01 03:59:59'),
  (5, 1, 'Ended', 1, 0, 0, 1, 1, '2026-01-05 08:00:00', 'UTC', NULL, '2026-02-01 00:00:00');
INSERT INTO kimai2_activities (id, project_id, name, visible, time_budget, budget, billable, created_at)
VALUES (4, 1, 'Unused', 1, 0, 0, 1, '2026-01-05 08:00:00'), (5, 3, 'Of a hidden project', 1, 0, 0, 1, '2026-01-05 08:00:00'),
  (6, NULL, 'Global', 1, 0, 0, 1, '2026-01-05 08:00:00');
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 1), (2, 3), (3, 1);
UPDATE kimai2_activities SET number = '0006', comment = 'Text', budget = 1000.5, time_budget = 5400, budget_type = 'month', invoice_text = 'Invoice' WHERE id = 1;
UPDATE kimai2_activities SET number = '0007', budget = 20 WHERE id = 2;
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1), (3, 1), (3, 3);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (3, 1), (5, 2);
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'color', 'blue', 1), (1, 'secret', 'x', 0);
UPDATE kimai2_users SET alias = 'The <Lead>', account = '77', color = '#ff0000' WHERE username = 'lead';
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_team' AS name UNION SELECT 'create_team' UNION SELECT 'edit_team' UNION SELECT 'delete_team' UNION
  SELECT 'permissions_teamlead_customer' UNION SELECT 'permissions_teamlead_project' UNION SELECT 'permissions_teamlead_activity'
) p WHERE r.name = 'ROLE_TEAMLEAD';
