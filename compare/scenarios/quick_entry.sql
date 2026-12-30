-- The times of a week in one table, also with a favorite and with a bookmark
-- of a record that does not exist.
-- /en/quick_entry/
-- /en/quick_entry/?date=2026-05-13
-- /en/quick_entry/?date=2026-05-17
-- /en/quick_entry/?date=2026-03-04
-- /en/quick_entry/?date=2026-03-04&user=3
-- /en/quick_entry/?date=2026-05-13&user=2
-- /en/quick_entry/?date=no-date&user=99
-- /de/quick_entry/?date=2026-01-04
-- /ja/quick_entry/?date=2026-12-28
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'favorite', 'recent', '[3,9999,4]' FROM kimai2_users WHERE username IN ('worker', 'boss');
UPDATE kimai2_projects SET start = '2026-03-03 00:00:00', end = '2026-05-20 23:59:59' WHERE id = 2;
