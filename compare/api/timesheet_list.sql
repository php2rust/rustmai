-- The list of the time records and the recent ones, with teams.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
UPDATE kimai2_timesheet SET modified_at = '2026-05-01 10:00:00' WHERE id BETWEEN 101 AND 120;
UPDATE kimai2_timesheet SET modified_at = '2026-06-01 10:00:00' WHERE id BETWEEN 121 AND 125;
UPDATE kimai2_tags SET visible = 0 WHERE id = 2;
