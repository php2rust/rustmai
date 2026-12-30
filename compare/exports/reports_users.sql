-- The Excel files of the reports.
-- /en/reporting/user/week_export?date=2026-05-10
-- /en/reporting/user/month_export?date=2026-05-10&user=2
-- /en/reporting/user/year_export?date=2026-05-10&sumType=rate
-- /en/reporting/users/week_export?date=2026-05-10
-- /en/reporting/users/month_export?date=2026-05-10&sumType=rate
-- /en/reporting/users/year_export?date=2026-05-10
-- /de/reporting/user/week_export?date=2026-05-10
-- /de/reporting/user/month_export?date=2026-05-10&user=2
-- /de/reporting/user/year_export?date=2026-05-10&sumType=rate
-- /de/reporting/users/week_export?date=2026-05-10
-- /de/reporting/users/month_export?date=2026-05-10&sumType=rate
-- /de/reporting/users/year_export?date=2026-05-10
-- /ja/reporting/user/week_export?date=2026-05-10
-- /ja/reporting/user/month_export?date=2026-05-10&user=2
-- /ja/reporting/user/year_export?date=2026-05-10&sumType=rate
-- /ja/reporting/users/week_export?date=2026-05-10
-- /ja/reporting/users/month_export?date=2026-05-10&sumType=rate
-- /ja/reporting/users/year_export?date=2026-05-10
-- /en/reporting/user/week_export?date=2020-05-10
-- /en/reporting/users/month_export?date=2020-05-10
-- /en/reporting/users/week_export?date=x&project=1
-- /en/reporting/user/month_export?date=x
-- /en/reporting/user/year_export?date=2026-05-10&sumType=internalRate
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'B', '#112233'), (2, 'a', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id = 1 OR u.username = 'boss' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id < 3 OR u.username = 'boss' AND t.id = 2;
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (2, 2);
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_reporting' AS name UNION SELECT 'view_other_reporting' UNION SELECT 'view_other_timesheet'
  UNION SELECT 'view_rate_own_timesheet' UNION SELECT 'view_rate_other_timesheet'
) p
ON DUPLICATE KEY UPDATE allowed = 1;
UPDATE kimai2_projects SET name = '1.50' WHERE id = 1;
UPDATE kimai2_activities SET name = '0012' WHERE id = 2;
