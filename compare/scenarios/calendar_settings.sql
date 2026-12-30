-- The calendar with other settings, and with the text and the tags of a record.
-- /en/calendar/
-- /en/calendar/?user=2
INSERT INTO kimai2_configuration (name, value) VALUES
  ('calendar.dragdrop_amount', '3'), ('calendar.dragdrop_data', '1'), ('calendar.week_numbers', '0'),
  ('calendar.weekends', '0'), ('calendar.day_limit', '6'), ('calendar.businessHours.begin', '09:30'),
  ('calendar.visibleHours.end', '20:00'), ('calendar.slot_duration', '00:15:00'),
  ('calendar.title_pattern', '{description}'), ('calendar.google.api_key', 'a<b'), ('timesheet.default_begin', '08:15');
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'timezone' AS name, 'America/New_York' AS value UNION SELECT 'calendar_initial_view', 'agendaWeek'
) p WHERE u.username = 'worker';
