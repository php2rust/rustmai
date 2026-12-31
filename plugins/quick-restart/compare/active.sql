-- The page with an active record.
-- signs in
-- /en/quick-start
-- /ca/quick-start
UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE `user` = 2 ORDER BY id LIMIT 1;
