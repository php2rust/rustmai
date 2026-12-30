-- The dashboard with all boxes, and with budgets and teams. The records are around today.
-- /en/dashboard/
-- /en/dashboard/edit/
-- /de/dashboard/
-- /ja/dashboard/edit/
-- /ar/dashboard/
UPDATE kimai2_timesheet SET start_time = start_time + INTERVAL DATEDIFF(CURRENT_DATE, '2026-05-10') DAY,
  end_time = end_time + INTERVAL DATEDIFF(CURRENT_DATE, '2026-05-10') DAY WHERE id > 100;
UPDATE kimai2_timesheet SET date_tz = DATE(start_time) WHERE id > 100;
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'dashboard', 'default', '[{"id":"PaginatedWorkingTimeChart","options":{"type":"line"}},{"id":"activeRecordings","options":[]},{"id":"activeUsersMonth","options":[]},{"id":"activeUsersToday","options":[]},{"id":"activeUsersTotal","options":[]},{"id":"activeUsersWeek","options":[]},{"id":"activeUsersYear","options":[]},{"id":"AmountMonth","options":[]},{"id":"AmountToday","options":[]},{"id":"amountTotal","options":[]},{"id":"AmountWeek","options":{"color":"pink","icon":"clock"}},{"id":"AmountYear","options":[]},{"id":"DurationMonth","options":[]},{"id":"DurationToday","options":[]},{"id":"durationTotal","options":[]},{"id":"DurationWeek","options":[]},{"id":"DurationYear","options":[]},{"id":"TotalsActivity","options":[]},{"id":"TotalsCustomer","options":[]},{"id":"TotalsProject","options":[]},{"id":"TotalsUser","options":[]},{"id":"UserAmountMonth","options":[]},{"id":"UserAmountToday","options":[]},{"id":"UserAmountTotal","options":[]},{"id":"UserAmountWeek","options":[]},{"id":"UserAmountYear","options":[]},{"id":"userDurationMonth","options":[]},{"id":"userDurationToday","options":[]},{"id":"userDurationTotal","options":[]},{"id":"userDurationWeek","options":[]},{"id":"userDurationYear","options":[]},{"id":"UserTeamProjects","options":[]},{"id":"UserTeams","options":{"title":"teams"}},{"id":"DailyWorkingTimeChart","options":[]},{"id":"Unknown","options":[]}]' FROM kimai2_users;
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'B', '#112233'), (2, 'a', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id = 1 OR u.username = 'boss' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id < 3 OR u.username = 'boss' AND t.id > 1;
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1), (2, 1), (2, 2), (3, 2);
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (3, 3);
UPDATE kimai2_projects SET budget = id * 5000.5, time_budget = IF(id = 2, 3600000, 0), budget_type = IF(id = 2, 'month', NULL);
UPDATE kimai2_customers SET visible = 1;
UPDATE kimai2_projects SET visible = 1;
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'budget_team_project' AS name UNION SELECT 'time_team_project' UNION SELECT 'view_team_member' UNION SELECT 'view_user'
) p WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD')
ON DUPLICATE KEY UPDATE allowed = 1;
