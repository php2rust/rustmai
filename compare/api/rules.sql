-- Strict rules, and messages in German.
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.allow_overlapping_records', '0'),
  ('timesheet.rules.long_running_duration', '60'),
  ('timesheet.rules.allow_zero_duration', '0');
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT id, 'language', 'de' FROM kimai2_users WHERE username = 'worker'
ON DUPLICATE KEY UPDATE value = 'de';
