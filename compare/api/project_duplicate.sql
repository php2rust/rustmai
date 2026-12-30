-- Projects with activities, teams, rates and own fields, and a team lead who can copy one of them.
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
INSERT INTO kimai2_configuration (name, value) VALUES ('project.number_format', 'P-{pc,3}'), ('activity.number_format', 'A-{ac,3}'),
  ('project.copy_teams_on_create', '1');
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT u.id, t.id, u.username = 'lead' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id = 1 OR u.username = 'boss' AND t.id = 3;
UPDATE kimai2_projects SET number = '0001', comment = 'First line\r\nSecond', order_number = 'PO 1', order_date = '2026-03-01 23:00:00',
  start = '2026-03-04 23:00:00', locked_until = '2026-03-15', timezone = 'Europe/Berlin', invoice_text = 'Text', budget = 12.5, time_budget = 3600 WHERE id = 1;
UPDATE kimai2_projects SET number = 'P-006', start = '2026-01-31 15:00:00', end = '2026-06-30 14:59:59', timezone = 'Asia/Tokyo', budget = 100, budget_type = 'month', billable = 0 WHERE id = 2;
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, billable, global_activities, created_at)
VALUES (4, 1, 'Empty', 1, 0, 0, 1, 0, '2026-01-05 08:00:00'), (5, 1, REPEAT('ü', 145), 1, 0, 0, 1, 1, '2026-01-05 08:00:00'),
  (6, 1, 'Wrong activity', 1, 0, 0, 1, 1, '2026-01-05 08:00:00');
INSERT INTO kimai2_activities (id, project_id, name, number, comment, visible, color, time_budget, budget, budget_type, billable, invoice_text, created_at)
VALUES (4, 1, 'Zoo', '77', 'Text', 0, '#ff0000', 60, 7.5, 'month', 0, 'Invoice', '2026-01-05 08:00:00'),
  (5, 1, 'Alpha', NULL, NULL, 1, NULL, 0, 0, NULL, 1, NULL, '2026-01-05 08:00:00'), (6, 6, 'Before', NULL, NULL, 1, NULL, 0, 0, NULL, 1, NULL, '2026-01-05 08:00:00'),
  (7, 6, '<wrong>', NULL, NULL, 1, NULL, 0, 0, NULL, 1, NULL, '2026-01-05 08:00:00');
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (1, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (4, 2), (4, 3), (5, 1);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (1, 'hidden', NULL, 0);
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (4, 'size', 'large', 1);
INSERT INTO kimai2_projects_rates (user_id, project_id, rate, fixed, internal_rate) VALUES (NULL, 1, 80.5, 0, 40.255), (@lead, 1, 100, 1, NULL);
INSERT INTO kimai2_activities_rates (user_id, activity_id, rate, fixed, internal_rate) VALUES (@worker, 4, 5, 0, 4), (NULL, 5, 6, 1, NULL);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'create_project' AS name UNION SELECT 'create_activity' UNION SELECT 'edit_teamlead_project'
) p WHERE r.name = 'ROLE_TEAMLEAD';
