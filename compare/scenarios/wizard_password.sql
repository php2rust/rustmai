-- An administrator asked a user for a new password. Each page sends the user to
-- the form for it, also when the first steps are not finished.
-- signs in
-- /en/wizard/password
-- /ja/wizard/password
-- /en/wizard/next/
-- /en/wizard/profile
-- /en/timesheet/
-- /en/profile/lead/password
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (@worker, '__pw_reset__', '1'), (@lead, '__pw_reset__', '1');
DELETE FROM kimai2_user_preferences WHERE name = '__wizards__' AND user_id = @worker;
