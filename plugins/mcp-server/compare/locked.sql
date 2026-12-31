INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of march 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of march 2026 23:59:59'),
  ('timesheet.rules.lockdown_grace_period', '+10 days');
UPDATE kimai2_timesheet SET start_time = '2026-03-10 08:00:00' WHERE id = 190;
