-- The rules for the times are strict.
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.allow_future_times', '0'),
  ('timesheet.rules.allow_zero_duration', '0'),
  ('timesheet.rules.allow_overlapping_records', '0'),
  ('timesheet.rules.long_running_duration', '480'),
  ('timesheet.active_entries.hard_limit', '1');
