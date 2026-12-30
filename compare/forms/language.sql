-- A user with the German language, a time zone and 24 hours, and one with a Japanese date.
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (@worker, 'locale', 'de'), (@worker, 'timezone', 'Europe/Berlin'), (@lead, 'locale', 'ja'), (@lead, 'timezone', 'Asia/Tokyo');
