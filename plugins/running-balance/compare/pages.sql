-- The report for projects with and without a budget for each month.
-- signs in
-- /en/reporting/
-- /en/admin/runningbalance/report
-- /de/admin/runningbalance/report
-- /en/admin/runningbalance/report?project=1&timeResolution=0
-- /de/admin/runningbalance/report?project=1&timeResolution=0
-- /en/admin/runningbalance/report?project=1&timeResolution=1
-- /en/admin/runningbalance/report?project=2&timeResolution=0
-- /en/admin/runningbalance/report?project=2&timeResolution=1
-- /en/admin/runningbalance/report?project=3&timeResolution=0
-- /en/admin/runningbalance/report?project=99&timeResolution=0
-- /en/admin/runningbalance/report?project=1&timeResolution=7
-- /en/admin/runningbalance/report?project=1
-- Each project has other limits: a start before the first record, an end, and
-- a budget that is not for each month.
UPDATE kimai2_projects SET start = '2026-01-12 00:00:00', timezone = 'UTC', time_budget = 36000, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_projects SET start = '2026-02-01 00:00:00', end = '2026-05-20 23:59:59', timezone = 'UTC', time_budget = 5400, budget_type = 'month' WHERE id = 2;
UPDATE kimai2_projects SET start = '2026-02-01 00:00:00', timezone = 'UTC', time_budget = 5400, visible = 1 WHERE id = 3;
