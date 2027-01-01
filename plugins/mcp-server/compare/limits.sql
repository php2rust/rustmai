INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.active_entries.hard_limit', '2');
UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE id IN (107, 114);
