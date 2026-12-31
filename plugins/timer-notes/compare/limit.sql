-- More than one active record is allowed, so there is no button for the switch.
-- signs in
-- /en/dashboard/
-- /de/dashboard/
-- /es/dashboard/
-- /ar/dashboard/
-- /en/timesheet/
UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE `user` = 2 ORDER BY id LIMIT 1;
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.active_entries.hard_limit', '3');
