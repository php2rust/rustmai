-- Teams, and projects with many values.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id < 3 FROM kimai2_users u, kimai2_teams t WHERE u.username IN ('worker', 'lead');
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (1, 3), (2, 1);
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, billable, global_activities, created_at, timezone, start, end)
VALUES (4, 1, 'Unused', 1, 0, 0, 1, 1, '2026-01-05 08:00:00', 'America/New_York', '2026-03-01 05:00:00', '2099-04-01 03:59:59'),
  (5, 1, 'Ended', 1, 0, 0, 1, 1, '2026-01-05 08:00:00', 'UTC', NULL, '2026-02-01 00:00:00');
UPDATE kimai2_projects SET number = '0006', comment = 'Text', order_number = 'PO', order_date = '2026-03-01 23:00:00', start = '2026-03-04 23:00:00',
  end = '2026-12-31 22:59:59', locked_until = '2026-03-15', timezone = 'Europe/Berlin', budget = 1000.5, time_budget = 5400, budget_type = 'month',
  invoice_text = 'Invoice' WHERE id = 1;
UPDATE kimai2_projects SET number = '0007' WHERE id = 2;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'create_project' AS name UNION SELECT 'edit_teamlead_project' UNION SELECT 'permissions_teamlead_project' UNION SELECT 'edit_teamlead_customer'
) p WHERE r.name = 'ROLE_TEAMLEAD';
