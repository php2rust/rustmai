-- The first steps of users who have not seen all of them, and the list of the
-- locales. A user who has seen a step goes to the next one.
-- signs in
-- /en/wizard/next/
-- /en/wizard/previous/profile
-- /en/wizard/previous/intro
-- /en/wizard/previous/nothing
-- /en/wizard/previous/no.thing
-- /en/wizard/profile
-- /de/wizard/profile
-- /en/wizard/password
-- /en/wizard/finish
-- /ar/wizard/finish
-- /en/timesheet/
-- /en/wizard/intro
-- /ja/wizard/intro
-- /en/wizard/next/
DELETE FROM kimai2_user_preferences WHERE name IN ('__wizards__', 'skin', 'locale') AND user_id IN (@worker, @lead);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (@worker, '__wizards__', 'profile'), (@lead, 'skin', 'dark');
