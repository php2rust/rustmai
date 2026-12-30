-- The worker has two favorites, of which one does not exist. The list of the
-- lead is full, and the super admin has no list.
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'favorite', 'recent', IF(username = 'lead', '[191,198,205,212,219]', '[1,99999,3]')
FROM kimai2_users WHERE username IN ('worker', 'lead');
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, rate, timezone, date_tz, billable, exported, category)
SELECT 300, id, 1, 1, '2026-03-05 09:00:00', '2026-03-05 10:00:00', 3600, 10, 'UTC', '2026-03-05', 1, 0, 'work' FROM kimai2_users WHERE username = 'boss';
