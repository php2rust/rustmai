-- A form with the script, and the answers for it.
-- The clock stops, because each server shows other seconds.
-- signs in
-- /en/timesheet/create
-- /de/timesheet/
-- /plugins/description-suggestions
-- /plugins/description-suggestions?project=1
-- /plugins/description-suggestions?project=1&activity=1
-- /plugins/description-suggestions?project=1&activity=99
-- /plugins/description-suggestions?project=abc
-- /plugins/description-suggestions?project=1abc
-- /plugins/description-suggestions?project=-1&activity=1
UPDATE kimai2_timesheet SET description = CONCAT('Text ', id % 7, ' <b> ü/"', IF(id % 7 = 0, '\n2', '')) WHERE id % 3 > 0;
UPDATE kimai2_timesheet SET description = '' WHERE id % 9 = 0;
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
