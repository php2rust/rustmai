-- Other settings, and a user in New York whose week starts on a Sunday.
INSERT INTO kimai2_configuration (name, value) VALUES
  ('quick_entry.recent_activities', '2'), ('quick_entry.recent_activity_weeks', '1'), ('quick_entry.minimum_rows', '7'),
  ('timesheet.default_begin', '08:15'), ('timesheet.duration_increment', '30'), ('timesheet.mode', 'duration_fixed_begin'),
  ('timesheet.rules.allow_overlapping_records', '0');
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'timezone' AS name, 'America/New_York' AS value UNION SELECT 'first_weekday', 'sunday' UNION SELECT 'locale', 'en_US'
) p WHERE u.username IN ('worker', 'lead');
