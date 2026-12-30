-- The times of all users, with teams for users, customers, projects and
-- activities.
-- /en/team/timesheet/
-- /en/team/timesheet/?size=150
-- /en/team/timesheet/page/2
-- /en/team/timesheet/?orderBy=user&order=ASC&size=100
-- /en/team/timesheet/?orderBy=user&order=DESC
-- /en/team/timesheet/?orderBy=customer&order=ASC
-- /en/team/timesheet/?orderBy=nothing
-- /en/team/timesheet/?users[]=2
-- /en/team/timesheet/?users[]=3&users[]=2&size=25
-- /en/team/timesheet/?users[]=4
-- /en/team/timesheet/?users[]=99
-- /en/team/timesheet/?teams[]=1
-- /en/team/timesheet/?teams[]=1&teams[]=2
-- /en/team/timesheet/?teams[]=2&users[]=2
-- /en/team/timesheet/?teams[]=9
-- /en/team/timesheet/?tags[]=1&tags[]=99&teams[]=1&teams[]=9
-- /en/timesheet/?tags[]=1&tags[]=99&customers[]=1&customers[]=99
-- /en/team/timesheet/?state=2
-- /en/team/timesheet/?exported=4&billable=0
-- /en/team/timesheet/?projects[]=1&customers[]=1&activities[]=1
-- /en/team/timesheet/?searchTerm=line
-- /en/team/timesheet/?tags[]=1
-- /en/team/timesheet/?daterange=3/20/2026%20-%204/2/2026
-- /de/team/timesheet/
-- /en/team/timesheet/create
-- /en/team/timesheet/create?user=3&project=2&description=Hello
-- /en/team/timesheet/create?user=99
-- /en/team/timesheet/create_mu
-- /de/team/timesheet/create_mu?begin=2026-03-01&end=2026-03-01
-- /en/team/timesheet/1/edit
-- /en/team/timesheet/2/edit
-- /en/team/timesheet/5/edit
-- /en/team/timesheet/107/edit
-- /en/team/timesheet/190/edit
-- /en/team/timesheet/99999/edit
-- /en/team/timesheet/1/duplicate
-- /en/team/timesheet/107/duplicate
-- /en/team/timesheet/99999/duplicate
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (2, 2), (1, 1);
UPDATE kimai2_projects SET locked_until = '2026-04-10' WHERE id = 2;
UPDATE kimai2_activities SET visible = 0 WHERE id = 3;
