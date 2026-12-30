-- Breaks, no begin and end, and patterns for the names in the select boxes.
-- /en/timesheet/?size=150
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.break_time_active', '1'),
  ('timesheet.mode', 'duration_fixed_begin'),
  ('customer.choice_pattern', '{name} ({number})'),
  ('project.choice_pattern', '{parentTitle}{spacer}{name} {daterange}'),
  ('activity.choice_pattern', '{name} {comment}');
