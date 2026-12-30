-- The reports about users, with all permissions of each user.
-- /en/reporting/
-- /de/reporting/
-- /en/reporting/user/week
-- /en/reporting/user/month
-- /en/reporting/user/year
-- /en/reporting/user/week?date=2026-05-10
-- /en/reporting/user/week?date=2026-05-10&sumType=rate
-- /en/reporting/user/week?date=2026-05-10&sumType=internalRate&user=2
-- /en/reporting/user/week?date=2026-02-31
-- /en/reporting/user/week?date=x&sumType=x&user=x&unknown=1
-- /en/reporting/user/week?user=99
-- /en/reporting/user/week?user=
-- /de/reporting/user/week?date=2026-05-10
-- /ar/reporting/user/week?date=2026-05-10
-- /en/reporting/user/month?date=2026-05-10
-- /en/reporting/user/month?date=2026-05-31&sumType=rate&user=3
-- /en/reporting/user/month?date=2026-02-31
-- /de/reporting/user/month?date=2026-05-10&sumType=rate&user=2
-- /ja/reporting/user/month?date=2026-05-10
-- /en/reporting/user/year?date=2026-05-10
-- /en/reporting/user/year?date=2025-05-10&user=2
-- /en/reporting/user/year?date=2026-05-10&sumType=rate&user=3
-- /de/reporting/user/year?date=2026-05-10&sumType=internalRate
-- /ja/reporting/user/year?date=x
-- /en/reporting/users/week
-- /en/reporting/users/month
-- /en/reporting/users/year
-- /en/reporting/users/week?date=2026-05-10
-- /en/reporting/users/week?date=2026-05-10&sumType=rate&team=1
-- /en/reporting/users/week?date=2026-05-10&team=2&project=1
-- /en/reporting/users/week?date=2026-05-10&project=99
-- /en/reporting/users/week?date=2026-02-31&team=99&sumType=x
-- /en/reporting/users/week?date=x&project=1&unknown=1
-- /de/reporting/users/week?date=2026-05-10&project=1
-- /en/reporting/users/month?date=2026-05-10
-- /en/reporting/users/month?date=2026-05-10&sumType=rate&project=2
-- /en/reporting/users/month?date=2026-05-10&team=3
-- /en/reporting/users/month?date=2026-05-10&team=x
-- /ja/reporting/users/month?date=2026-05-10&sumType=internalRate
-- /en/reporting/users/year?date=2026-05-10
-- /en/reporting/users/year?date=2026-05-10&sumType=rate&team=1
-- /en/reporting/users/year?date=2020-05-10
-- /de/reporting/users/year?date=2026-05-10&project=1
-- /ar/reporting/users/year?date=2026-05-10&sumType=internalRate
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
