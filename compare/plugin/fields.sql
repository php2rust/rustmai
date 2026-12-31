-- The own fields of the example plugin with values, in all pages, lists and files.
-- signs in
-- /en/admin/customer/
-- /de/admin/customer/
-- /en/admin/customer/1/details
-- /de/admin/customer/2/details
-- /en/admin/customer/1/edit
-- /en/admin/customer/create
-- /en/admin/project/
-- /en/admin/project/1/details
-- /de/admin/project/2/details
-- /en/admin/project/1/edit
-- /en/admin/project/create
-- /en/admin/activity/
-- /en/admin/activity/1/details
-- /de/admin/activity/1/edit
-- /en/admin/activity/create
-- /en/timesheet/
-- /de/timesheet/
-- /en/timesheet/1/edit
-- /en/timesheet/1/duplicate
-- /en/timesheet/create
-- /en/team/timesheet/
-- /de/team/timesheet/1/edit
-- /en/team/timesheet/create_mu
-- /en/quick_entry/?date=2026-03-11
-- /de/quick_entry/?date=2026-05-13
-- /en/admin/user/
-- /de/admin/user/
-- /en/invoice/show
-- /en/invoice/template
-- /en/invoice/template/create
-- /en/invoice/template/1
-- /en/admin/export-template/create
-- /en/export/template-create
-- /en/export/
-- /en/export/data?renderer=print&daterange=1/1/2026%20-%2012/31/2026
-- /en/timesheet/export/print
-- /de/team/timesheet/export/print
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES
  (1, 'example_kind', 'large', 1), (1, 'example_since', '2025-02-03', 1), (1, 'example_origin', 'AT', 1), (1, 'example_secret', 'Hidden <b>', 0),
  (1, 'other', 'of another plugin', 1), (2, 'example_kind', 'unknown', 1), (2, 'example_since', '', 1);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES
  (1, 'example_code', 'A <1>', 1), (1, 'example_costs', '1234.5', 1), (2, 'example_code', NULL, 1), (2, 'example_costs', '0', 1);
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (1, 'example_level', '3.25', 1), (2, 'example_level', NULL, 1);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible)
SELECT id, 'example_place', IF(id = 2, 'Köln & Bonn', 'Berlin'), 1 FROM kimai2_timesheet WHERE id < 8;
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible)
SELECT id, 'example_urgent', id % 2, 1 FROM kimai2_timesheet WHERE id < 6;
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible)
SELECT id, 'example_visitors', id * 3, 1 FROM kimai2_timesheet WHERE id < 5;
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible)
SELECT id, 'example_way', id * 900, 1 FROM kimai2_timesheet WHERE id < 5;
REPLACE INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'example_mood', 'fine <b>' FROM kimai2_users WHERE username = 'worker';
