-- The report, the boxes and the amounts of the example plugin.
-- /en/reporting/
-- /en/dashboard/
-- /en/admin/customer/1/details
-- /en/admin/project/1/details
-- /en/admin/activity/1/details
-- /en/reporting/project_view
-- /en/reporting/project_daterange
-- /en/reporting/project_details?project=1
-- /en/reporting/user/week
-- /en/reporting/user/month
-- /en/reporting/users/month
-- /en/reporting/customer/monthly_projects/view
-- /en/export/?performSearch=performSearch
-- /en/admin/customer/1/delete
UPDATE kimai2_customers SET budget = 5000, time_budget = 360000 WHERE id = 1;
UPDATE kimai2_projects SET budget = 5000, time_budget = 360000, budget_type = IF(id = 2, 'month', NULL) WHERE id IN (1, 2);
UPDATE kimai2_activities SET budget = 500, time_budget = 36000, budget_type = 'month' WHERE id = 1;
