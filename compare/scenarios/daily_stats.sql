-- A row with the sums of each day.
-- /en/timesheet/?size=150
-- /en/timesheet/?size=20&orderBy=rate
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT id, 'daily_stats', '1' FROM kimai2_users WHERE username IN ('worker', 'lead');
