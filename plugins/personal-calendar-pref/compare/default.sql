-- The hours of the settings, for users without own hours.
-- signs in
-- /en/profile/worker/prefs
-- /en/calendar/
INSERT INTO kimai2_configuration (name, value) VALUES ('calendar.visibleHours.begin', '06:00'), ('calendar.visibleHours.end', '19:00') ON DUPLICATE KEY UPDATE value = VALUES(value);
