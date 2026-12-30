-- The calendar with its forms, its settings and the records to drag, with teams.
-- /en/calendar/
-- /en/calendar/worker
-- /en/calendar/?date=2026-03-10
-- /en/calendar/?date=2026-03-10&view=week
-- /en/calendar/?view=day
-- /en/calendar/?view=agendaWeek
-- /en/calendar/?view=year
-- /en/calendar/?date=
-- /en/calendar/?date=x
-- /en/calendar/?date=2026-02-31
-- /en/calendar/?user=2
-- /en/calendar/?user=3&view=day
-- /en/calendar/?user=4
-- /en/calendar/?user=
-- /en/calendar/?user=99
-- /en/calendar/?user=x&unknown=1
-- /de/calendar/?user=2
-- /ja/calendar/
-- /ar/calendar/
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT id, IF(username = 'boss', 2, 1), username <> 'worker' FROM kimai2_users WHERE username IN ('worker', 'lead', 'boss');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
UPDATE kimai2_projects SET color = '#00ff00' WHERE id = 1;
