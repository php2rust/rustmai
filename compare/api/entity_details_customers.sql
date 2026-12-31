-- Entities with own fields, rates and comments.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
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
UPDATE kimai2_customers SET number = '0001', comment = 'Text', company = 'Company', vat_id = 'VAT', contact = 'Contact', address = 'Street', address_line1 = 'One', postcode = '12345', city = 'Town', email = 'c@example.com', homepage = 'https://example.com', budget = 100.5, time_budget = 3600, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_projects SET budget = 50, time_budget = 1800, order_number = 'O-7', global_activities = 0 WHERE id = 2;
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'color', 'blue', 1), (1, 'secret', 'x', 0);
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (1, 'color', 'blue', 1), (1, 'secret', 'x', 0);
INSERT INTO kimai2_customers_comments (id, customer_id, created_by_id, message, created_at, pinned) VALUES
  (1, 1, (SELECT id FROM kimai2_users WHERE username = 'boss'), 'First <b>comment</b>', '2026-03-28 23:30:00', 0), (2, 1, (SELECT id FROM kimai2_users WHERE username = 'lead'), 'Second', '2026-03-29 03:30:00', 1);
INSERT INTO kimai2_projects_comments (id, project_id, created_by_id, message, created_at, pinned) VALUES
  (1, 1, (SELECT id FROM kimai2_users WHERE username = 'boss'), 'First <b>comment</b>', '2026-03-28 23:30:00', 0), (2, 1, (SELECT id FROM kimai2_users WHERE username = 'lead'), 'Second', '2026-03-29 03:30:00', 1);
INSERT INTO kimai2_customers_rates (id, user_id, customer_id, rate, fixed, internal_rate) VALUES (1, NULL, 1, 80.5, 0, 40.255), (2, 3, 1, 100, 1, NULL);
INSERT INTO kimai2_projects_rates (id, user_id, project_id, rate, fixed, internal_rate) VALUES (1, NULL, 1, 80.5, 0, 40.255), (2, 3, 1, 100, 1, NULL);
INSERT INTO kimai2_activities_rates (id, user_id, activity_id, rate, fixed, internal_rate) VALUES (1, NULL, 1, 80.5, 0, 40.255), (2, 3, 1, 100, 1, NULL);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES (1, 'color', 'blue', 1), (101, 'color', 'blue', 1);
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'edit_teamlead_customer' AS name UNION SELECT 'edit_teamlead_project' UNION SELECT 'edit_teamlead_activity' UNION SELECT 'comments_teamlead_customer' UNION SELECT 'comments_teamlead_project'
) p WHERE r.name = 'ROLE_TEAMLEAD';
