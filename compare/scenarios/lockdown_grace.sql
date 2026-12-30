-- March is locked, but the time to change it is not over.
-- /en/timesheet/?size=150
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.lockdown_period_start', 'first day of march 2026 00:00:00'),
  ('timesheet.rules.lockdown_period_end', 'last day of march 2026 23:59:59'),
  ('timesheet.rules.lockdown_grace_period', '+400 days');
