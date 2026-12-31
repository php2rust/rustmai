-- The times of all users, with teams.
-- /en/team/timesheet/export/csv
-- /en/team/timesheet/export/xlsx
-- /en/team/timesheet/export/print
-- /en/team/timesheet/export/print?users[]=2
-- /en/team/timesheet/export/csv?teams[]=1&orderBy=user
-- /en/team/timesheet/export/csv?users[]=3&customers[]=1
-- /en/team/timesheet/export/xlsx?projects[]=1&order=DESC
-- /en/team/timesheet/export/nothing
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 2), (1, 1);
UPDATE kimai2_projects SET locked_until = '2026-04-10' WHERE id = 1;
UPDATE kimai2_activities SET visible = 0 WHERE id = 3;
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'export_decimal', '1' FROM kimai2_users WHERE username = 'lead';
