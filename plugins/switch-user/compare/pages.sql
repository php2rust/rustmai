-- The page with the users, and a page with the menu of the account.
-- signs in
-- /en/admin/switch-user
-- /de/admin/switch-user
-- /en/timesheet/
INSERT INTO kimai2_users (username, email, password, enabled, roles, system_account) VALUES ('robot', 'robot@example.com', 'x', 1, '[]', 1), ('gone', 'gone@example.com', 'x', 0, '[]', 0);
