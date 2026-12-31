-- The buttons, and the list with the sums for each day.
-- The clock stops, because each server shows other seconds.
-- signs in
-- /en/timesheet/
-- /en/timesheet/export/ggsa
-- /de/timesheet/export/ggsa?daterange=01.03.2026+-+31.03.2026
-- /en/team/timesheet/export/ggsa
-- /en/timesheet/export/ggsa?searchTerm=nothing-has-this
UPDATE kimai2_timesheet SET description = CONCAT('Work **', id, '** <b>') WHERE id % 5 <> 0;
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
