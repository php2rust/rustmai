-- The reports about projects and customers, with the permissions of the installation.
-- /en/reporting/
-- /en/reporting/project_view
-- /en/reporting/project_inactive
-- /en/reporting/project_daterange?month=2026-04-01
-- /en/reporting/project_details?project=1
-- /en/reporting/customer/monthly_projects/view?date=2026-04-01
UPDATE kimai2_projects SET name = 'website', start = '2025-11-14 23:00:00', timezone = 'Europe/Berlin', budget = 5000.5, time_budget = 3600000, comment = 'A <b>comment</b>' WHERE id = 1;
UPDATE kimai2_projects SET budget = 1000, budget_type = 'month', time_budget = 90000, start = '2026-04-01 00:00:00', end = '2026-05-31 00:00:00', timezone = 'UTC' WHERE id = 2;
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, time_budget, budget, billable, created_at)
VALUES (10, 'tokyo <Trading>', 1, 'CH', 'CHF', 'UTC', 0, 0, 1, '2026-01-05 08:00:00'), (11, '10', 1, 'US', 'USD', 'UTC', 0, 0, 1, '2026-01-05 08:00:00');
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, budget_type, billable, global_activities, created_at, timezone, start, end, color)
VALUES (101, 1, 'Ended', 1, 36000, 0, 'month', 0, 0, '2026-01-05 08:00:00', 'America/New_York', NULL, '2026-02-01 04:59:59', NULL),
  (102, 3, 'Of a hidden customer', 1, 0, 100, NULL, 1, 1, '2026-01-05 08:00:00', NULL, NULL, NULL, NULL),
  (103, 10, '1.50', 1, 0, 10000, 'month', 1, 1, '2026-01-05 08:00:00', 'UTC', '2024-02-10 00:00:00', '2025-01-20 00:00:00', '#123456'),
  (104, 10, '1.5', 1, 7200, 0, NULL, 1, 1, '2026-01-05 08:00:00', 'UTC', NULL, NULL, '#ff0000'),
  (105, 11, 'No budget', 1, 0, 0, NULL, 1, 1, '2026-01-05 08:00:00', 'UTC', UTC_TIMESTAMP() + INTERVAL 20 DAY, NULL, NULL),
  (106, 1, 'Änderung', 1, 0, 0, NULL, 1, 1, '2026-01-05 08:00:00', 'UTC', NULL, NULL, NULL);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, hourly_rate, exported,
  timezone, internal_rate, billable, category, date_tz, `break`)
SELECT u.id, 1 + (d.day + p.id) % 2, p.id, UTC_DATE() - INTERVAL d.day DAY + INTERVAL 8 HOUR, UTC_DATE() - INTERVAL d.day DAY + INTERVAL 9 HOUR,
  3600 + p.id, 40.555, 40, d.day % 2, 'UTC', 20.125, p.id % 3 > 0, 'work', UTC_DATE() - INTERVAL d.day DAY, 0
FROM kimai2_users u, kimai2_projects p, (SELECT 0 AS day UNION SELECT 1 UNION SELECT 6 UNION SELECT 20 UNION SELECT 400) d
WHERE u.username IN ('worker', 'boss') AND p.id IN (1, 2, 102, 103, 105);
UPDATE kimai2_users SET alias = 'Bob "the lead"' WHERE username = 'lead';
