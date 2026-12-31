-- The script, and no script without the permission.
-- The clock stops, because each server shows other seconds.
-- signs in
-- /en/timesheet/
-- /de/calendar/
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
