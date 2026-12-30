-- The records of March are locked.
-- /en/timesheet/?size=150
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of march 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of march 2026 23:59:59'),
  ('timesheet.rules.lockdown_grace_period', '+10 days');
