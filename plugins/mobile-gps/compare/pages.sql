-- The tracking and the area are active.
-- signs in
-- /en/admin/system-config/edit/gps_tracking
-- /de/admin/system-config/edit/gps_tracking
-- /en/admin/permissions
-- /en/profile/worker/prefs
-- /en/profile/lead/prefs
-- /en/timesheet/?size=150
-- /en/timesheet/create
DELETE FROM kimai2_configuration WHERE name LIKE 'gps.%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('gps.tracking_enabled', '1'), ('gps.geofence_enabled', '1'),
  ('gps.geofence_center_lat', '52.5162748'), ('gps.geofence_center_lng', '13'),
  ('gps.geofence_radius', '500');
DELETE FROM kimai2_user_preferences WHERE name = 'gps_tracking_enabled';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (2, 'gps_tracking_enabled', '1'), (3, 'gps_tracking_enabled', '0');
-- The tracking is not active.
-- signs in
-- /en/admin/system-config/edit/gps_tracking
-- /en/profile/worker/prefs
DELETE FROM kimai2_configuration WHERE name LIKE 'gps.%';
