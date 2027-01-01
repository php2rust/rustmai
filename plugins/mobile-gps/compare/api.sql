DELETE FROM kimai2_configuration WHERE name LIKE 'gps.%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('gps.tracking_enabled', '1'), ('gps.geofence_enabled', '1'),
  ('gps.geofence_center_lat', '52.5162748'), ('gps.geofence_center_lng', '13'),
  ('gps.geofence_radius', '500');
DELETE FROM kimai2_user_preferences WHERE name = 'gps_tracking_enabled';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (2, 'gps_tracking_enabled', '1'), (3, 'gps_tracking_enabled', '0');
DELETE FROM kimai2_timesheet_meta WHERE name LIKE 'gps_%';
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES
  (190, 'gps_start_location', '52.5, 13.4', 1);
