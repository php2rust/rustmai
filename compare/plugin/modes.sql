-- The pages with the modes of the example plugin, and its rows for the
-- permissions.
-- signs in
-- /en/admin/permissions
-- /en/admin/system-config/
-- /de/admin/system-config/
-- /en/timesheet/
-- /en/timesheet/create
-- /en/calendar/
-- /en/quick_entry
-- /api/config/timesheet
REPLACE INTO kimai2_configuration (name, value) VALUES
  ('timesheet.mode', 'morning'), ('timesheet.rounding.default.mode', 'short');
