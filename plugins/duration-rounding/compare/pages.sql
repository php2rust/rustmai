-- The pages that show the fields.
-- signs in
-- /en/admin/customer/
-- /en/admin/project/
-- /en/admin/activity/
-- /de/admin/customer/1/edit
-- /en/admin/project/create
-- /en/admin/activity/create
-- /en/admin/customer/1/details
-- /en/admin/project/1/details
-- /en/admin/activity/3/details
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'glorpen_duration', '20', 0);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'glorpen_duration', '0', 0);
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (3, 'glorpen_duration', '7', 0);
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
