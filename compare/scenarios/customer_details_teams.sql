-- The page of a customer for members and leads of teams.
-- /en/admin/customer/1/details
-- /en/admin/customer/2/details
-- /en/admin/customer/3/details
-- /en/admin/customer/1/projects/1
-- /en/admin/customer/2/projects/1
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'Büro', NULL), (3, 'C', NULL), (4, 'No members', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' OR (u.username = 'boss' AND t.id = 1) FROM kimai2_users u, kimai2_teams t
WHERE (u.username IN ('worker', 'lead') AND t.id < 3) OR (u.username = 'boss' AND t.id < 4);
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1), (1, 2), (1, 4), (2, 3);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities, created_at)
SELECT 100 + seq, 1, CONCAT('Project ', seq), 1, 100, 3600, 1, 1, '2026-01-05 08:00:00' FROM seq_1_to_4;
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (101, 1), (102, 3), (103, 2), (103, 1);
UPDATE kimai2_customers SET budget = 500, time_budget = 3600 WHERE id = 1;
INSERT INTO kimai2_customers_comments (customer_id, created_by_id, message, created_at, pinned)
SELECT 1, id, username, '2026-03-28 23:30:00', 0 FROM kimai2_users WHERE username IN ('worker', 'lead');
INSERT INTO kimai2_customers_rates (user_id, customer_id, rate, fixed, internal_rate) VALUES (NULL, 1, 80, 0, 40);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_team_customer' AS name UNION SELECT 'time_team_customer' UNION SELECT 'comments_team_customer'
  UNION SELECT 'details_team_customer' UNION SELECT 'view_team_project' UNION SELECT 'time_team_project'
) p WHERE r.name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'edit_teamlead_customer' AS name UNION SELECT 'permissions_teamlead_customer' UNION SELECT 'create_project'
  UNION SELECT 'create_activity' UNION SELECT 'delete_project' UNION SELECT 'create_export'
) p WHERE r.name = 'ROLE_TEAMLEAD';
