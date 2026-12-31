-- Users without a contract, and a user who selected the boxes.
-- signs in
-- /en/dashboard/
-- /en/dashboard/edit
-- /en/dashboard/add-widget/MissingHoursWidget
-- /en/reporting/missing-hours
-- /en/reporting/missing-hours?all=1
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%';
INSERT INTO kimai2_bookmarks (user_id, type, name, content) SELECT id, 'dashboard', 'default', '[{"id":"UserAmountToday","options":[]}]' FROM kimai2_users WHERE username = 'lead';
