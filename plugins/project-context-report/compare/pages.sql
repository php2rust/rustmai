-- Projects with budgets and dates, and activities with the same names.
-- signs in
-- /en/reporting/
-- /en/reporting/project/context/view
-- /en/reporting/project/context/view?project=1
-- /en/reporting/project/context/view?project=1&month=2026-03-15
-- /en/reporting/project/context/view?project=2&month=2026-03-01
-- /en/reporting/project/context/view?project=3&month=2026-03-01
-- /en/reporting/project/context/view?project=901&month=2026-03-01
-- /en/reporting/project/context/view?project=902&month=2026-03-01
-- /en/reporting/project/context/view?project=903&month=2026-03-01
-- /en/reporting/project/context/view?project=99999&month=2026-03-01
-- /en/reporting/project/context/view?project=901&month=x
-- /en/reporting/project/context/view?project=&month=2026-03-01
-- /de/reporting/project/context/view?project=901&month=2026-03-31
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT r.id, p.permission, 1 FROM kimai2_roles r, (SELECT 'view_reporting' AS permission UNION SELECT 'details_project' UNION SELECT 'time_project' UNION SELECT 'view_project') p
  WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD') ON DUPLICATE KEY UPDATE allowed = 1;
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, budget_type, start, `end`, timezone, billable, global_activities, comment, color) VALUES
  (901, 1, 'Budget <b>', 1, 5000, 360000, NULL, '2026-01-15 00:00:00', '2026-06-20 23:59:59', 'UTC', 1, 1, 'A *text* with\nlines', '#ff0000'),
  (902, 2, 'Monthly', 1, 100, 0, 'month', '2026-03-01 00:00:00', '2026-03-10 23:59:59', 'UTC', 1, 1, NULL, NULL),
  (903, 1, 'Time only', 1, 0, 3600, 'month', NULL, NULL, 'UTC', 0, 1, '', NULL);
INSERT INTO kimai2_activities (id, name, visible, billable, time_budget, budget, color) VALUES
  (901, 'b', 1, 1, 0, 0, NULL), (902, 'A', 1, 1, 0, 0, '#00ff00'), (903, 'same', 1, 1, 0, 0, NULL), (904, 'same', 1, 1, 0, 0, NULL), (905, '<i>x</i>', 1, 1, 0, 0, NULL);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`)
  SELECT u.id, a.id, p.id, m.day, m.day, 60 * (a.id - 880) * u.id, 10.55 * u.id * (p.id - 890), 0, 'UTC', 7.005, a.id % 2, 'work', '2026-03-04 08:00:00', DATE(m.day), 0
  FROM kimai2_users u, kimai2_activities a, kimai2_projects p, (SELECT '2026-03-01 00:00:00' AS day UNION SELECT '2026-03-31 23:59:59' UNION SELECT '2026-04-02 08:00:00') m
  WHERE a.id > 900 AND p.id > 900 AND (u.id + a.id + p.id) % 4 > 0;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (2, 901, 1, '2026-03-05 08:00:00', NULL, 0, 0, 0, 'UTC', 0, 1, 'work', '2026-03-05 08:00:00', '2026-03-05', 0);
