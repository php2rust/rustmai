-- Records with an amount of 0, and amounts without a rate.
UPDATE kimai2_timesheet SET modified_at = '2026-05-01 12:30:00';
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = 0 WHERE id IN (101, 104);
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = 50 WHERE id = 102;
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = 50, duration = 0 WHERE id = 105;
UPDATE kimai2_timesheet SET rate = 0, fixed_rate = 0, exported = 1, modified_at = NULL WHERE id = 107;
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = NULL, fixed_rate = NULL WHERE id = 108;
UPDATE kimai2_timesheet SET rate = 5, hourly_rate = NULL, fixed_rate = NULL WHERE id IN (109, 110, 111);
UPDATE kimai2_timesheet SET billable = 1 WHERE id BETWEEN 101 AND 110;
