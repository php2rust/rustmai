-- Targets of projects and customers of both kinds, hidden ones, and a clock that runs.
-- signs in
-- /en/reporting/
-- /en/reporting/weekly_targets
-- /en/reporting/weekly_targets?date=2026-03-04
-- /en/reporting/weekly_targets?date=2026-03-08
-- /en/reporting/weekly_targets?date=2026-03-09
-- /en/reporting/weekly_targets?date=2020-01-01
-- /en/reporting/weekly_targets?date=x
-- /en/reporting/weekly_targets?date=
-- /it/reporting/weekly_targets?date=2026-03-04
-- /de/reporting/weekly_targets?date=2026-03-04
-- /en/admin/project/
-- /en/admin/customer/
-- /en/admin/project/901/details
-- /en/admin/customer/901/details
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT r.id, p.permission, 1 FROM kimai2_roles r, (SELECT 'view_reporting' AS permission UNION SELECT 'report:project') p
  WHERE r.name = 'ROLE_USER' ON DUPLICATE KEY UPDATE allowed = 1;
INSERT INTO kimai2_configuration (name, value) VALUES ('weekly_targets.datetime_format', 'mdy');
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, billable, budget, time_budget) VALUES
  (901, 'ärger', 1, 'DE', 'EUR', 'UTC', 1, 0, 0), (902, 'Zebra', 1, 'DE', 'EUR', 'UTC', 1, 0, 0), (903, 'apple', 1, 'DE', 'EUR', 'UTC', 1, 0, 0),
  (904, 'hidden', 0, 'DE', 'EUR', 'UTC', 1, 0, 0), (905, 'Apple', 1, 'DE', 'EUR', 'UTC', 1, 0, 0), (906, 'limit only', 1, 'DE', 'EUR', 'UTC', 1, 0, 0);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES
  (901, 901, 'goal', 1, 0, 0, 1, 1), (902, 901, 'limit', 1, 0, 0, 1, 1), (903, 902, 'b', 1, 0, 0, 1, 1), (904, 902, 'A', 1, 0, 0, 1, 1),
  (905, 903, 'without <b>', 1, 0, 0, 1, 1), (906, 904, 'of a hidden customer', 1, 0, 0, 1, 1), (907, 905, 'hidden', 0, 0, 0, 1, 1), (908, 906, 'first', 1, 0, 0, 1, 1), (909, 906, 'second', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES
  (901, 'weekly_target', '7200', 1), (901, 'weekly_target_type', 'at_least', 1), (902, 'weekly_target', '3600', 1), (902, 'weekly_target_type', 'at_most', 1),
  (904, 'weekly_target', '36000', 1), (906, 'weekly_target', '60', 1), (907, 'weekly_target', '60', 1), (905, 'weekly_target', '0', 1),
  (908, 'weekly_target', '600', 1), (908, 'weekly_target_type', 'at_most', 1), (909, 'weekly_target', '86400', 1), (909, 'weekly_target_type', 'at_most', 1);
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES
  (902, 'weekly_target', '18000', 1), (902, 'weekly_target_type', 'nonsense', 1), (904, 'weekly_target', '18000', 1), (1, 'weekly_target', '1800', 1), (1, 'weekly_target_type', 'at_most', 1);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`)
  SELECT u.id, 1, p.id, m.day, m.day, 61 * (p.id % 100 + 1) * u.id * 7, 1, 0, 'UTC', 1, 1, 'work', '2026-03-04 08:00:00', DATE(m.day), 0
  FROM kimai2_users u, kimai2_projects p, (SELECT '2026-03-02 00:00:00' AS day UNION SELECT '2026-03-08 23:59:59' UNION SELECT '2026-03-09 08:00:00') m
  WHERE p.id <> 903 OR u.id <> 1;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (2, 1, 905, '2026-03-08 23:00:00', NULL, 0, 0, 0, 'UTC', 0, 1, 'work', '2026-03-08 08:00:00', '2026-03-08', 0);
