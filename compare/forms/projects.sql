-- Projects with an end, a lock and hidden activities.
UPDATE kimai2_projects SET start = '2026-03-05', end = '2026-03-20' WHERE id = 1;
UPDATE kimai2_projects SET locked_until = '2026-03-15' WHERE id = 2;
UPDATE kimai2_activities SET visible = 0 WHERE id = 1;
