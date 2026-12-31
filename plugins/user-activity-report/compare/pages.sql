-- Both reports with names that are the same, in a group, or numbers.
-- signs in
-- /en/reporting/
-- /en/reporting/customer/monthly_activities/view
-- /en/reporting/customer/monthly_activities/view?date=2026-03-01
-- /en/reporting/customer/monthly_activities/view?date=2026-03-15&sumType=rate&decimal=1
-- /en/reporting/customer/monthly_activities/view?date=2026-03-01&sumType=internalRate&project=1
-- /en/reporting/customer/monthly_activities/view?date=2026-03-01&team=1
-- /en/reporting/customer/monthly_activities/view?date=x&project=1
-- /en/reporting/customer/monthly_activities/view?date=2020-01-01&decimal=1
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2026-03-01
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2026-03-15&sumType=rate&decimal=1
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2026-03-01&sumType=internalRate&project=1
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2026-03-01&team=1
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=x&project=1
-- /en/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2020-01-01&decimal=1
-- /de/reporting/customer/monthly_activities/view?date=2026-03-15&sumType=rate&decimal=1
-- /fr/reporting/customer/monthly_activities/reporting/customer/monthly_activities_grouped/view?date=2026-03-01
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT r.id, p.permission, 1 FROM kimai2_roles r, (SELECT 'view_other_reporting' AS permission UNION SELECT 'view_reporting' UNION SELECT 'report:other' UNION SELECT 'report:customer') p
  WHERE r.name = 'ROLE_TEAMLEAD' ON DUPLICATE KEY UPDATE allowed = 1;
INSERT INTO kimai2_activities (id, name, visible, billable, time_budget, budget) VALUES
  (901, '00 - Direktkontakt', 1, 1, 0, 0), (902, '10 - Fallbezogene Arbeit', 1, 1, 0, 0), (903, '20 - Fahrzeit', 1, 1, 0, 0),
  (904, '10', 1, 1, 0, 0), (905, '9', 1, 1, 0, 0), (906, 'same', 1, 1, 0, 0), (907, 'same', 1, 1, 0, 0), (908, 'a <b>', 1, 1, 0, 0);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`)
  SELECT u.id, a.id, 1 + a.id % 2, '2026-03-04 08:00:00', '2026-03-04 09:00:00', 60 * (a.id - 880) * u.id, 10.55 * u.id, 0, 'UTC', 7.005, a.id % 2, 'work', '2026-03-04 08:00:00', '2026-03-04', 0
  FROM kimai2_users u, kimai2_activities a WHERE a.id > 900 AND (u.id + a.id) % 4 > 0;
