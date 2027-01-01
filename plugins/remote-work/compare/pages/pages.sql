-- The pages when a manager approves each day.
-- signs in
-- /en/remote-work/
-- /es/remote-work/?date=2026-01-01
-- /en/remote-work/?date=2026-01-01&user=2
-- /en/remote-work/?date=2026-01-01&user=3
-- /en/remote-work/?date=2025-06-01
-- /en/remote-work/?date=2026-01-01&user=901
-- /en/remote-work/?date=x
-- /en/remote-work/?date=2026-01-01&user=999
-- /de/remote-work/?date=2026-05-01
-- /ar/remote-work/?date=2026-05-01
-- /en/remote-work/create/homeoffice
-- /en/remote-work/create/business_trip/2/2026-04-03
-- /es/remote-work/create/homeoffice/1/2026-04-03
-- /en/remote-work/create/homeoffice/999/x
-- /en/remote-work/create/homeoffice/901/2024-02-29
-- /en/remote-work/create/other
-- /en/remote-work/create/homeoffice/x
-- /en/remote-work/edit/902
-- /en/remote-work/edit/903
-- /en/remote-work/edit/911
-- /en/remote-work/edit/999
-- /en/remote-work/edit/x
-- /ja/remote-work/edit/903
-- /en/profile/worker
-- /en/profile/boss
-- /en/admin/user/
-- /en/admin/system-config/edit/remote_work
-- /en/dashboard/
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (901, 'zoë.w', 'zoe@example.com', 'x', 'Zoë "W" <b>, Ärger & Söhne', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (901, 'A');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 901, 0), (3, 901, 1);
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR name = 'holidays';
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, d.name, d.value FROM kimai2_users u, (
  SELECT 'work_contract_type' AS name, 'day' AS value UNION SELECT 'work_monday', '28800' UNION SELECT 'work_tuesday', '27000' UNION SELECT 'work_wednesday', '28800' UNION SELECT 'work_thursday', '28800' UNION SELECT 'work_friday', '0') d
WHERE u.id <> 901;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'work_start_day', '2026-03-03'), (2, 'work_last_day', '2026-11-30');
DELETE FROM kimai2_remote_work;
INSERT INTO kimai2_remote_work (id, user_id, type, date, half_day, comment, status, created_by, created_date) VALUES
  (901, 2, 'homeoffice', '2026-03-02', 0, 'Before the contract', 'approved', 2, '2026-01-02 03:04:05'),
  (902, 2, 'homeoffice', '2026-03-03', 0, '', 'approved', 2, '2026-01-02 03:04:05'),
  (903, 2, 'business_trip', '2026-03-04', 1, 'Tokyo <b>; a, b \\ c', 'approved', 2, '2026-01-02 03:04:05'),
  (904, 2, 'business_trip', '2026-03-05', 0, 'Rejected', 'rejected', 2, '2026-01-02 03:04:05'),
  (905, 2, 'homeoffice', '2026-03-06', 1, 'New one', 'new', 2, '2026-01-02 03:04:05'),
  (906, 2, 'business_trip', '2026-04-07', 0, '日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 日本語 ', 'new', 2, '2026-01-02 03:04:05'),
  (907, 2, 'homeoffice', '2026-12-01', 0, 'After the contract', 'approved', 2, '2026-01-02 03:04:05'),
  (908, 2, 'homeoffice', '2025-12-31', 1, 'Last year', 'new', 2, '2026-01-02 03:04:05'),
  (909, 2, 'business_trip', '2027-01-01', 0, 'Next year', 'approved', 2, '2026-01-02 03:04:05'),
  (910, 3, 'homeoffice', '2026-03-03', 0, 'Of the lead', 'new', 3, '2026-01-02 03:04:05'),
  (911, 1, 'business_trip', '2026-03-03', 0, 'Of the boss', 'approved', 1, '2026-01-02 03:04:05'),
  (912, 1, 'homeoffice', '2026-02-28', 0, 'A Saturday', 'approved', 1, '2026-01-02 03:04:05'),
  (913, 2, 'homeoffice', '2026-03-03', 1, 'The same day', 'new', 2, '2026-01-02 03:04:05'),
  (914, 901, 'homeoffice', '2026-05-05', 0, 'Zoë', 'approved', 901, '2026-01-02 03:04:05');
INSERT INTO kimai2_configuration (name, value) VALUES ('remote_work.approval_required', '1') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_configuration (name, value) VALUES ('remote_work.caldav_enabled', '1'), ('remote_work.caldav_url', 'http://calendar.example.com:8080/dav/{username}'), ('remote_work.caldav_username', 'x'), ('remote_work.caldav_password', 'y') ON DUPLICATE KEY UPDATE value = VALUES(value);
