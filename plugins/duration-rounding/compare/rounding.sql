-- The durations are rounded to 30 minutes. The first project, the third
-- activity, and the first two customers have a number of their own.
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rounding.default.duration', '30'), ('timesheet.rounding.default.mode', 'closest');
UPDATE kimai2_projects SET global_activities = 1;
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'glorpen_duration', '20', 0), (2, 'glorpen_duration', '20', 0);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'glorpen_duration', '0', 0);
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (3, 'glorpen_duration', '7', 0);
