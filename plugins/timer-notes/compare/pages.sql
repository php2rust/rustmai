-- The page with an active record of one user.
-- signs in
-- /en/dashboard/
-- /de/dashboard/
-- /es/dashboard/
-- /ar/dashboard/
-- /en/timesheet/
UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE `user` = 2 ORDER BY id LIMIT 1;
