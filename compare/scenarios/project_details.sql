-- The page of a project, with budgets, activities, comments and rates.
-- /en/admin/project/1/details
-- /en/admin/project/2/details
-- /en/admin/project/3/details
-- /en/admin/project/101/details
-- /en/admin/project/102/details
-- /en/admin/project/99/details
-- /de/admin/project/1/details
-- /ja/admin/project/1/details
-- /ar/admin/project/2/details
-- /en/admin/project/1/activities/1
-- /en/admin/project/1/activities/2
-- /en/admin/project/1/activities/9
-- /en/admin/project/1/activities/0
-- /en/admin/project/3/activities/1
-- /en/admin/project/99/activities/1
UPDATE kimai2_projects SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', order_number = 'PO "1"', order_date = '2026-03-01 23:00:00',
  start = '2026-03-04 23:00:00', end = '2026-12-31 22:59:59', locked_until = '2026-03-15', timezone = 'Europe/Berlin', invoice_text = 'Text', budget = 1234.567,
  time_budget = 360000 WHERE id = 1;
UPDATE kimai2_projects SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90 WHERE id = 2;
UPDATE kimai2_customers SET number = 'C-1' WHERE id = 1;
INSERT INTO kimai2_projects (id, customer_id, name, visible, time_budget, budget, budget_type, billable, global_activities, created_at, timezone, end)
VALUES (101, 1, 'Ended', 1, 36000, 0, 'month', 0, 0, '2026-01-05 08:00:00', 'America/New_York', '2026-02-01 04:59:59'),
  (102, 3, 'Of a hidden customer', 1, 0, 100, NULL, 1, 1, '2026-01-05 08:00:00', NULL, NULL);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (1, 'hidden', 'x', 0);
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, color, time_budget, billable, created_at, comment)
SELECT 100 + seq, 1, CONCAT(ELT(1 + seq % 3, 'Activity ', 'Änderung ', 'activity '), LPAD(seq, 2, '0')), seq % 4 <> 0, 0,
  IF(seq % 2, '#ff8800', NULL), 0, seq % 5 <> 0, '2026-01-05 08:00:00', ELT(1 + seq % 3, NULL, 'A <i>note</i>\nmore', '') FROM seq_1_to_12;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, hourly_rate, exported,
  timezone, internal_rate, billable, category, date_tz, `break`)
SELECT u.id, 1, p.id, UTC_TIMESTAMP(), UTC_TIMESTAMP(), 3600 + p.id, 40.555, 40, 0, 'UTC', 20.125, p.id % 2, 'work', UTC_DATE(), 0
FROM kimai2_users u, kimai2_projects p WHERE u.username IN ('worker', 'boss');
INSERT INTO kimai2_projects_comments (project_id, created_by_id, message, created_at, pinned)
SELECT 1, u.id, m.text, '2026-03-28 23:30:00' + INTERVAL m.id * 5 + u.id HOUR, m.id = 2 FROM kimai2_users u, (
  SELECT 1 AS id, 'Short' AS text UNION SELECT 2, 'Two\r\nlines <b>x</b> https://example.com/a?b=1&c=2' UNION SELECT 3, '0'
) m;
INSERT INTO kimai2_projects_rates (user_id, project_id, rate, fixed, internal_rate)
SELECT id, 1, id * 10.555, id % 2, IF(id = 3, NULL, id * 5) FROM kimai2_users WHERE username <> 'admin';
INSERT INTO kimai2_projects_rates (user_id, project_id, rate, fixed, internal_rate) VALUES (NULL, 1, 0, 1, 0), (NULL, 2, 70, 0, NULL);
UPDATE kimai2_users SET alias = 'Bob "the lead"' WHERE username = 'lead';
