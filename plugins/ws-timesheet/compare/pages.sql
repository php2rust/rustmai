-- The page with the records of a person, for a day, a week and a month.
-- signs in
-- /en/time-editor/
-- /en/time-editor/entries
-- /en/time-editor
-- /en/time-editor/?user=2&date=2026-03-20
-- /en/time-editor/?user=2&date=2026-03-20&view=day
-- /en/time-editor/?user=2&date=2026-03-31&view=month
-- /de/time-editor/?user=2&date=2026-03-04&view=week
-- /pl/time-editor/?user=2&date=2026-03-04&view=month
-- /ja/time-editor/?user=3&date=2026-03-05&view=day
-- /en/time-editor/?user=0
-- /en/time-editor/?user=99
-- /en/time-editor/?user=5&date=2026-03-05
-- /en/time-editor/?user=x
-- /en/time-editor/?user[]=2
-- /en/time-editor/?view[]=day
-- /en/time-editor/?date=2026-02-31&view=day
-- /en/time-editor/?date=no-date&view=year
-- /en/time-editor/?date=2026-3-4
-- /en/time-editor/?date=2026-01-31&view=month
-- /en/time-editor/entries?user=2&date=2026-03-04
-- /en/time-editor/entries?user=2&date=2026-03-04&view=month
-- /en/time-editor/entries?user=99
-- /en/timesheet/
-- /en/timesheet/create
-- /en/timesheet/101/edit
-- /en/team/timesheet/create
-- /en/quick_entry/?date=2026-03-04&user=2
-- /pl/quick_entry/?date=2026-03-04
-- /en/quick_entry/?date=0&user=0
UPDATE kimai2_projects SET start = '2026-03-03 00:00:00', end = '2026-05-20 23:59:59' WHERE id = 2;
UPDATE kimai2_timesheet SET billable = 0, description = '</script><b>Text</b> & "more"' WHERE id = 3;
UPDATE kimai2_timesheet SET end_time = NULL, duration = NULL WHERE id = 103;
INSERT INTO kimai2_users (id, username, email, password, enabled, registration_date, roles, auth, system_account)
VALUES (5, 'gone', 'gone@example.com', 'x', 0, '2026-01-01 00:00:00', '[]', 'kimai', 0);
UPDATE kimai2_timesheet SET user = 5 WHERE id = 5;
