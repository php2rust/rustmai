-- The lead has columns for both displays.
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'columns', 'timesheet', '{"date":true,"duration":true}' FROM kimai2_users WHERE username = 'lead'
UNION SELECT id, 'columns', 'timesheet_mobile', '{"date":true,"project":true}' FROM kimai2_users WHERE username = 'lead';
