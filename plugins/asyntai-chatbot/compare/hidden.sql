-- The chat is only on the page for the sign-in, and its address is wrong.
-- signs in
-- /en/admin/asyntai
-- /en/login
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
INSERT INTO kimai2_configuration (name, value) VALUES ('asyntai.site_id', 'abc'), ('asyntai.script_url', 'https://asyntai.com.example.com/a.js'), ('asyntai.show_users', '0');
