-- Breaks, projects with an end and a lock, and a hidden activity.
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.break_time_active', '1');
UPDATE kimai2_projects SET locked_until = '2026-03-15' WHERE id = 2;
UPDATE kimai2_projects SET start = '2026-03-01', end = '2026-03-04' WHERE id = 1;
UPDATE kimai2_activities SET visible = 0 WHERE id = 1;
