-- Users who have not seen all first steps, and one who needs a new password.
DELETE FROM kimai2_user_preferences WHERE name = '__wizards__' AND user_id IN (@worker, @lead);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (@lead, '__wizards__', 'intro'),
  ((SELECT id FROM kimai2_users WHERE username = 'boss'), '__pw_reset__', '1')
ON DUPLICATE KEY UPDATE value = '1';
