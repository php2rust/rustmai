-- The records to start again. The worker has two favorites, of which one does
-- not exist, and one of a project that is hidden. The list of the lead is full.
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'favorite', 'recent', IF(username = 'lead', '[191,198,205,212,219]', '[1,99999,4,3]')
FROM kimai2_users WHERE username IN ('worker', 'lead');
-- /en/favorite/timesheet/
-- /de/favorite/timesheet/
