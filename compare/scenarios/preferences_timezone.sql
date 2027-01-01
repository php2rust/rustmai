-- A user without a time zone gets that of the person who opens the page.
-- /en/profile/worker/prefs
-- /en/profile/lead/prefs
UPDATE kimai2_users SET roles = '["ROLE_SUPER_ADMIN"]' WHERE username = 'worker';
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT id, 'timezone', 'America/New_York' FROM kimai2_users WHERE username = 'worker';
