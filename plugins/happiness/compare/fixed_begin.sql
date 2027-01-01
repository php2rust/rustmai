-- The mode `duration_fixed_begin`.
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (1, 'timezone', 'America/New_York') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timezone', 'Europe/Stockholm') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.mode', 'duration_fixed_begin');
