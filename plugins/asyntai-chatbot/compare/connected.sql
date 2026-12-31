-- The chat is on all pages.
-- signs in
-- /en/admin/asyntai
-- /de/admin/asyntai
-- /en/timesheet/
-- /en/login
-- /en/resetting/request
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
INSERT INTO kimai2_configuration (name, value) VALUES ('asyntai.site_id', 'abc_-9'), ('asyntai.script_url', 'https://cdn.asyntai.com/a&b.js'), ('asyntai.account_email', 'a+b@example.test');
