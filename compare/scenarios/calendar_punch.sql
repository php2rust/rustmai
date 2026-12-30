-- The calendar for users who cannot change the times, and without records to drag.
-- /en/calendar/
-- /en/calendar/?user=2
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.mode', 'punch'), ('calendar.dragdrop_amount', '0');
