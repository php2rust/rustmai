-- No record in the far future.
DELETE FROM kimai2_configuration WHERE name = 'timesheet.rules.allow_future_times' OR name = 'timesheet.rules.long_running_duration';
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rules.allow_future_times', '1'), ('timesheet.rules.long_running_duration', '0'), ('guidelines.future_mode', 'same_day'), ('guidelines.future_minutes', '120');
