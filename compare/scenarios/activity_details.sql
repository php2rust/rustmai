-- The page of an activity, with budgets, records and rates.
-- /en/admin/activity/1/details
-- /en/admin/activity/2/details
-- /en/admin/activity/3/details
-- /en/admin/activity/101/details
-- /en/admin/activity/102/details
-- /en/admin/activity/103/details
-- /en/admin/activity/99/details
-- /de/admin/activity/1/details
-- /ja/admin/activity/2/details
-- /ar/admin/activity/3/details
UPDATE kimai2_activities SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', budget = 12345.678, time_budget = 360000, color = '#ff8800' WHERE id = 1;
UPDATE kimai2_activities SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90, invoice_text = 'Text' WHERE id = 2;
UPDATE kimai2_activities SET budget = 1234.5, number = '=1+1', billable = 0 WHERE id = 3;
UPDATE kimai2_customers SET number = 'C-1' WHERE id = 1;
INSERT INTO kimai2_activities (id, project_id, name, visible, time_budget, budget, budget_type, billable, created_at)
VALUES (101, 1, 'Hidden', 0, 36000, 0, 'month', 0, '2026-01-05 08:00:00'), (102, 3, 'Of a hidden project', 1, 0, 100, NULL, 1, '2026-01-05 08:00:00'),
  (103, NULL, 'Global without a value', 1, 0, 0, NULL, 1, '2026-01-05 08:00:00');
INSERT INTO kimai2_configuration (name, value) VALUES ('defaults.customer.currency', 'CHF');
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (1, 'hidden', 'x', 0);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, hourly_rate, exported,
  timezone, internal_rate, billable, category, date_tz, `break`)
SELECT u.id, a.id, 1, UTC_TIMESTAMP(), UTC_TIMESTAMP(), 3600 + a.id, 40.555, 40, 0, 'UTC', 20.125, a.id % 2, 'work', UTC_DATE(), 0
FROM kimai2_users u, kimai2_activities a WHERE u.username IN ('worker', 'boss');
INSERT INTO kimai2_activities_rates (user_id, activity_id, rate, fixed, internal_rate)
SELECT id, 1, id * 10.555, id % 2, IF(id = 3, NULL, id * 5) FROM kimai2_users WHERE username <> 'admin';
INSERT INTO kimai2_activities_rates (user_id, activity_id, rate, fixed, internal_rate) VALUES (NULL, 1, 0, 1, 0), (NULL, 2, 70, 0, NULL), (NULL, 3, 5000, 0, 1);
UPDATE kimai2_users SET alias = 'Bob "the lead"' WHERE username = 'lead';
