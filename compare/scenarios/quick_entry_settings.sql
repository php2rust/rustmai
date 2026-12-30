-- The times of a week with other settings and for a user in New York, whose
-- week starts on a Sunday.
-- /en/quick_entry/
-- /en/quick_entry/?date=2026-05-13
-- /en/quick_entry/?date=2026-05-17&user=2
-- /en/quick_entry/?date=2026-06-01
-- /en/quick_entry/?date=2026-11-01
INSERT INTO kimai2_configuration (name, value) VALUES
  ('quick_entry.recent_activities', '2'), ('quick_entry.recent_activity_weeks', '1'), ('quick_entry.minimum_rows', '7'),
  ('timesheet.default_begin', '08:15'), ('timesheet.duration_increment', '30'), ('timesheet.mode', 'duration_fixed_begin');
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'timezone' AS name, 'America/New_York' AS value UNION SELECT 'first_weekday', 'sunday' UNION SELECT 'locale', 'en_US'
) p WHERE u.username IN ('worker', 'lead');
