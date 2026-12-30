-- The list of the teams and the pages of the forms. A team lead sees the own teams.
-- /en/admin/teams/
-- /en/admin/teams/page/2
-- /en/admin/teams/page/9
-- /en/admin/teams/?size=10
-- /en/admin/teams/?size=100
-- /en/admin/teams/?users[]=2
-- /en/admin/teams/?users[]=2&users[]=4&size=100
-- /en/admin/teams/?users[]=3&searchTerm=B
-- /en/admin/teams/?users[]=99
-- /en/admin/teams/?users=2
-- /en/admin/teams/?searchTerm=team+1
-- /en/admin/teams/?searchTerm=100%25
-- /en/admin/teams/?searchTerm=t_am
-- /en/admin/teams/?searchTerm=!team
-- /en/admin/teams/?searchTerm=a:b
-- /en/admin/teams/?searchTerm=a:b+team
-- /en/admin/teams/?searchTerm=nothing-has-this
-- /en/admin/teams/?orderBy=name&order=DESC
-- /en/admin/teams/?orderBy=nope&order=nope
-- /en/admin/teams/?searchTerm[]=a&unknown=1
-- /de/admin/teams/
-- /ja/admin/teams/?users[]=2
-- /ar/admin/teams/
-- /en/admin/teams/create
-- /en/admin/teams/1/edit
-- /en/admin/teams/2/edit
-- /en/admin/teams/3/edit
-- /en/admin/teams/99/edit
-- /en/admin/teams/1/edit_member
-- /en/admin/teams/3/edit_member
-- /en/admin/teams/1/duplicate
-- /en/admin/teams/3/duplicate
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
INSERT INTO kimai2_teams (id, name) SELECT 1000 + seq, CONCAT('team ', seq) FROM seq_1_to_60;
INSERT INTO kimai2_teams (id, name) VALUES (2000, '100%'), (2001, 'Ünused & <b>'), (2002, 'A (1)');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'boss' FROM kimai2_users u, kimai2_teams t WHERE t.id BETWEEN 1001 AND 1012 AND u.username IN ('worker', 'boss');
