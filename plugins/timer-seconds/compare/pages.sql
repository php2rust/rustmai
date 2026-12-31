-- Pages with times, durations and a clock that runs.
-- The clock stops, because each server shows other seconds.
-- signs in
-- /en/timesheet/
-- /de/timesheet/
-- /ja/timesheet/
-- /ar/timesheet/
-- /en/timesheet/1/edit
-- /de/timesheet/1/edit
-- /en/team/timesheet/
-- /en/calendar/
-- /en/admin/project/1/details
-- /en/reporting/user/week?date=2026-03-04
-- /en/reporting/user/month?date=2026-03-04
-- /en/reporting/users/week?date=2026-03-04
-- /en/quick_entry/2026-03-04
-- /en/profile/worker
UPDATE kimai2_timesheet SET start_time = start_time + INTERVAL 17 SECOND, end_time = end_time + INTERVAL 41 SECOND, duration = duration + 24 WHERE id % 2 = 0 AND end_time IS NOT NULL;
UPDATE kimai2_timesheet SET duration = -3725 WHERE id = 1;
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
