-- The form with and without values of a link.
-- signs in
-- /en/period_insert
-- /de/period_insert
-- /en/period_insert?project=1&activity=1&description=Text&tags=one,two&monday=0&sunday=1
-- /en/period_insert?project=99&activity=x&user=2&monday=maybe
-- /en/period_insert?user=2&activity=2
-- /en/timesheet/
-- /en/admin/permissions
-- /en/admin/system-config/
SELECT 1;

-- Other modes of the time tracking.
-- signs in
-- /en/period_insert
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.mode', 'duration_fixed_begin'), ('timesheet.rules.break_time_active', '1'), ('timesheet.duration_increment', '15'), ('timesheet.rules.long_running_duration', '240');
