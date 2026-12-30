-- Teams for a customer, a project and activities, and a locked project.
-- /en/timesheet/?size=150
-- /en/timesheet/?projects[]=2
-- /en/timesheet/?projects[]=1&activities[]=2
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 2), (1, 1);
UPDATE kimai2_projects SET locked_until = '2026-04-10' WHERE id = 1;
UPDATE kimai2_activities SET visible = 0 WHERE id = 3;
