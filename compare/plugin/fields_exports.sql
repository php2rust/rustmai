-- The own fields of the example plugin in exported files and in stored templates.
-- /en/admin/customer/export
-- /de/admin/customer/export
-- /en/admin/project/export
-- /de/admin/project/export
-- /en/admin/activity/export
-- /en/admin/user/export
-- /en/timesheet/export/csv
-- /de/timesheet/export/csv
-- /en/timesheet/export/xlsx
-- /en/timesheet/export/print
-- /en/timesheet/export/pdf
-- /en/team/timesheet/export/csv
-- /de/team/timesheet/export/xlsx
-- /en/team/timesheet/export/print
-- /en/team/timesheet/export/pdf
-- /en/timesheet/export/901
-- /de/team/timesheet/export/902
-- POST /en/export/data?renderer=csv&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=xlsx&daterange=2026-03-01+-+2026-04-30&state=3&exported=5
-- POST /en/export/data?renderer=pdf&daterange=2026-03-01+-+2026-05-31&state=3&exported=1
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
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'With own fields', 'csv', NULL, '["id","timesheet.meta.example_place","timesheet.meta.example_urgent","customer.meta.example_kind","customer.meta.example_since","project.meta.example_code","activity.meta.example_level","user.meta.example_mood","customer.meta.example_secret","timesheet.meta.other"]', '{"user_access":true}'),
  (902, 'With other own fields', 'xlsx', 'de', '["id","timesheet.meta.example_visitors","timesheet.meta.example_way","project.meta.example_costs"]', '{"user_access":true}');
