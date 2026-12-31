-- The preference in the two forms, and the script.
-- The clock stops, because each server shows other seconds.
-- signs in
-- /en/profile/worker/prefs
-- /de/profile/worker/prefs
-- /en/profile/worker/edit
-- /en/profile/lead/edit
-- /en/admin/user/create
-- /en/timesheet/
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'follow_host_timezone', '1'), (2, 'timezone', 'Asia/Tokyo') ON DUPLICATE KEY UPDATE value = VALUES(value);
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
