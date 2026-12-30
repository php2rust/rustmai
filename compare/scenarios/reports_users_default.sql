-- The reports about users with the permissions that the roles have.
-- /en/reporting/
-- /en/reporting/user/week?date=2026-05-10&user=2
-- /en/reporting/user/month?date=2026-05-10&user=3&sumType=rate
-- /en/reporting/user/year?date=2026-05-10
-- /en/reporting/users/week?date=2026-05-10
-- /en/reporting/users/month?date=2026-05-10&sumType=rate
-- /en/reporting/users/year?date=2026-05-10
UPDATE kimai2_timesheet SET billable = id % 2;
