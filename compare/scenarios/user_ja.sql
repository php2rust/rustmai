-- Japanese formats and time.
-- /en/timesheet/?size=150
-- /en/timesheet/page/2
-- /en/admin/customer/?visibility=3
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'locale' AS name, 'ja' AS value
  UNION SELECT 'timezone', 'Asia/Tokyo'
  UNION SELECT 'first_weekday', 'monday'
) p WHERE u.username IN ('worker', 'lead');
