-- A system with one customer has no field for it. A user keeps the own
-- selection of columns.
-- signs in
-- /en/timesheet/
-- /en/timesheet/create
UPDATE kimai2_customers SET visible = 0 WHERE id <> 1;
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'columns', 'timesheet', '{"starttime":true,"actions":true}' FROM kimai2_users;
