-- Times are rounded, and the menus have larger steps.
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rounding.default.begin', '15'),
  ('timesheet.rounding.default.end', '10'),
  ('timesheet.rounding.default.duration', '30'),
  ('timesheet.rounding.default.mode', 'closest'),
  ('timesheet.duration_increment', '15'),
  ('timesheet.time_increment', '5');
