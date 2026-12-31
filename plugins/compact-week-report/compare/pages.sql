-- The report with each rounding, format and week.
-- signs in
-- /en/reporting/
-- /en/reporting/user/compact-week?date=2026-03-04
-- /de/reporting/user/compact-week?date=2026-03-04
-- /ar/reporting/user/compact-week?date=2026-03-04
-- /en/reporting/user/compact-week?date=2026-03-04&decimal=0
-- /en/reporting/user/compact-week?date=2026-03-04&decimal=Yes
-- /en/reporting/user/compact-week?date=2026-03-04&rounding=nearest_15
-- /en/reporting/user/compact-week?date=2026-03-04&rounding=nearest_60&decimal=0
-- /en/reporting/user/compact-week?date=2026-03-04&rounding=up_30
-- /en/reporting/user/compact-week?date=2026-03-04&rounding=up_60&decimal=0
-- /en/reporting/user/compact-week?date=2026-03-04&rounding=wrong
-- /en/reporting/user/compact-week?date=2026-02-11
-- /en/reporting/user/compact-week?date=wrong
-- /en/reporting/user/compact-week?date=
-- /en/reporting/user/compact-week
-- /en/reporting/user/compact-week?date[]=1
UPDATE kimai2_timesheet SET duration = duration + 437 WHERE id IN (1, 3);
UPDATE kimai2_timesheet SET duration = -3725 WHERE id = 2;
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
