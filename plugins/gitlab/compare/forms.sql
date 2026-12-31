-- The settings of the server.
INSERT INTO kimai2_configuration (name, value) VALUES ('gitlab_private_token', 'a token'), ('gitlab_instance_base_url', 'http://127.0.0.1:9');
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR, duration = 3600 WHERE end_time IS NULL;
