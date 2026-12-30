-- German formats, New York time, weeks from Sunday.
-- /en/timesheet/?size=150
-- /en/timesheet/page/2
-- /en/admin/customer/?visibility=3
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'locale' AS name, 'de' AS value
  UNION SELECT 'timezone', 'America/New_York'
  UNION SELECT 'first_weekday', 'sunday'
) p WHERE u.username IN ('worker', 'lead');
