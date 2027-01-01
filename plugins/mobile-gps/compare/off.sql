DELETE FROM kimai2_configuration WHERE name LIKE 'gps.%';
DELETE FROM kimai2_user_preferences WHERE name = 'gps_tracking_enabled';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (2, 'gps_tracking_enabled', '1'), (3, 'gps_tracking_enabled', '0');
