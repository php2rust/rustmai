-- The calendars and the boxes that the example plugin adds.
-- /en/calendar/
-- /de/calendar/?user=2
-- /en/calendar/?user=3&view=week
-- /api/timesheets/recent
-- /api/timesheets/recent?size=2
REPLACE INTO kimai2_configuration (name, value) VALUES ('calendar.google.api_key', 'key-1'), ('calendar.dragdrop_amount', '2'), ('calendar.dragdrop_data', '1');
UPDATE kimai2_timesheet SET billable = 0 WHERE id % 3 = 0;
