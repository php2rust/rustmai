-- The fields of the users.
-- signs in
-- /en/profile/worker/prefs
-- /en/admin/user/
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'tax_number', '123' FROM kimai2_users WHERE username = 'worker';
