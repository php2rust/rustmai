-- The page with the settings, with changed settings and a period that nobody
-- can change.
-- signs in
-- /en/admin/system-config/
-- /de/admin/system-config/
-- /ar/admin/system-config/
-- /en/admin/system-config/edit/timesheet
-- /en/admin/system-config/edit/lockdown_period
-- /en/admin/system-config/edit/authentication
-- /en/admin/system-config/edit/customer
-- /ja/admin/system-config/edit/calendar
-- /en/admin/system-config/edit/branding
-- /en/admin/system-config/edit/unknown
-- /en/admin/system-config/update/timesheet
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.mode', 'punch'), ('timesheet.default_begin', '08:30'),
  ('timesheet.rules.allow_future_times', '0'), ('timesheet.active_entries.hard_limit', '3'),
  ('timesheet.time_increment', '15'), ('timesheet.duration_increment', '0'),
  ('timesheet.rules.lockdown_period_start', '2025-01-01 00:00:00,2025-02-01 00:00:00'),
  ('timesheet.rules.lockdown_period_end', '2025-02-28 23:59:59'),
  ('timesheet.rules.lockdown_period_timezone', 'America/New_York'),
  ('timesheet.rules.lockdown_grace_period', '+10 days'),
  ('timesheet.rounding.default.mode', 'closest'), ('timesheet.rounding.default.days', 'sunday,monday'),
  ('invoice.rounding_mode', 'decimal'), ('user.registration', '1'), ('user.password_reset', '0'),
  ('user.password_strength', '3'), ('user.theme', 'dark'),
  ('defaults.customer.timezone', 'Asia/Tokyo'), ('defaults.customer.country', 'JP'),
  ('defaults.customer.language', 'pt_BR'), ('defaults.customer.currency', 'CHF'),
  ('customer.choice_pattern', '{company}{spacer}{name}'),
  ('project.choice_pattern', '{daterange}{spacer}{parentTitle}{spacer}{name}'),
  ('activity.choice_pattern', '{comment}'), ('defaults.user.locale', 'de_CH'),
  ('theme.color_choices', 'Red|#ff0000,Blue|#0000ff'), ('theme.branding.company', 'A <b>& Co'),
  ('theme.avatar_url', '1'), ('calendar.slot_duration', '01:00:00'),
  ('calendar.title_pattern', '{project} - {activity}');
