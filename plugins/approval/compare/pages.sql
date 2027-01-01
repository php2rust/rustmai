-- The weeks, the lists, the overtime and the settings.
-- signs in
-- /en/approval/week_by_user
-- /en/approval/week_by_user?user=2&date=2026-11-02
-- /en/approval/week_by_user?user=2&date=2026-11-11
-- /en/approval/week_by_user?user=2&date=2026-11-19
-- /en/approval/week_by_user?user=2&date=2026-11-23
-- /en/approval/week_by_user?user=3&date=2026-11-02
-- /en/approval/week_by_user?user=3&date=2026-11-16
-- /en/approval/week_by_user?user=981&date=2026-11-09
-- /en/approval/week_by_user?user=1&date=2026-11-02
-- /en/approval/week_by_user?user=982&date=2026-11-02
-- /en/approval/week_by_user?user=99999&date=2026-11-02
-- /en/approval/week_by_user?user=2&date=x
-- /en/approval/week_by_user?user=x
-- /en/approval/week_by_user?user=2&date=2026-10-05
-- /de/approval/week_by_user?user=2&date=2026-11-02
-- /fr/approval/week_by_user?user=2&date=2026-11-09
-- /en/approval/to_approve
-- /en/approval/overtime_by_user
-- /en/approval/overtime_by_user?user=2
-- /en/approval/overtime_by_user?user=3
-- /en/approval/overtime_by_user?user=981
-- /en/approval/overtime_by_user?user=1
-- /en/approval/overtime_by_user?user=x
-- /de/approval/overtime_by_user?user=2
-- /en/approval/overtime_by_all
-- /de/approval/overtime_by_all
-- /en/approval/settings
-- /de/approval/settings
-- /en/approval/settings_workday_history
-- /en/approval/settings_overtime
-- /en/approval/create_workday_history
-- /en/approval/create_overtime_history
-- /de/approval/create_workday_history
-- /en/homepage
-- /en/admin/permissions
DELETE FROM kimai2_ext_approval_history;
DELETE FROM kimai2_ext_approval;
DELETE FROM kimai2_ext_approval_workday_history;
DELETE FROM kimai2_ext_approval_overtime_history;
UPDATE kimai2_users SET alias = 'Wanda <b>Worker</b>' WHERE id = 2;
DELETE FROM kimai2_users WHERE id IN (981, 982, 983);
INSERT INTO kimai2_users (id, username, email, password, enabled, roles, registration_date) VALUES
  (981, 'anna', 'anna@example.com', 'x', 1, '[]', '2026-01-01 00:00:00'),
  (982, 'Gone', 'gone@example.com', 'x', 0, '[]', '2026-01-01 00:00:00'),
  (983, 'zoe', 'zoe@example.com', 'x', 1, '[]', '2026-01-01 00:00:00');
INSERT INTO kimai2_teams (id, name, color) VALUES (981, 'Team & co', NULL), (982, 'Second team', NULL);
INSERT INTO kimai2_users_teams (id, user_id, team_id, teamlead) VALUES
  (981, 3, 981, 1), (982, 2, 981, 0), (983, 981, 981, 0), (984, 982, 981, 0), (985, 3, 982, 0), (986, 983, 982, 1);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (2, 'work_contract_type', 'day'), (2, 'work_monday', '28800'), (2, 'work_tuesday', '28800'), (2, 'work_wednesday', '14400'),
  (2, 'work_friday', '20000'), (3, 'work_contract_type', 'day'), (3, 'work_monday', '3600'), (3, 'work_sunday', '1800')
  ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone) VALUES
  (981, 'Days off', 1, 'DE', 'EUR', 'Europe/Berlin');
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities, timezone) VALUES
  (981, 981, 'Holiday', 1, 0, 0, 0, 1, 'Europe/Berlin');
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, timezone, billable, modified_at, date_tz, category, internal_rate, exported) VALUES
  (901, 2, 1, 1, '2026-11-02 08:00:00', '2026-11-02 12:00:00', 14400, 'Build <b>it</b>', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-02', 'work', 0, 0),
  (902, 2, 2, 1, '2026-11-02 12:30:00', '2026-11-02 17:00:00', 16200, 'Build <b>it</b>', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-02', 'work', 0, 0),
  (903, 2, 1, 2, '2026-11-03 08:00:00', '2026-11-03 14:30:00', 23400, NULL, 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-03', 'work', 0, 0),
  (904, 2, 1, 2, '2026-11-04 06:00:00', '2026-11-04 18:30:00', 45000, 'Long day
second line', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-04', 'work', 0, 0),
  (905, 2, 1, 1, '2026-11-05 04:00:00', '2026-11-05 05:00:00', 3600, 'After a short night', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-05', 'work', 0, 0),
  (906, 2, 1, 1, '2026-11-05 05:10:00', '2026-11-05 10:30:00', 19200, 'Short break', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-05', 'work', 0, 0),
  (907, 2, 2, 2, '2026-11-08 20:00:00', '2026-11-08 23:59:00', 14340, 'Sunday', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-08', 'work', 0, 0),
  (908, 2, 1, 1, '2026-11-09 08:00:00', '2026-11-09 16:00:00', 28800, 'x', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-09', 'work', 0, 0),
  (909, 2, 1, 1, '2026-11-10 09:00:00', '2026-11-10 19:30:00', 37800, 'x', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-10', 'work', 0, 0),
  (910, 2, 1, 1, '2026-11-10 20:00:00', '2026-11-10 21:00:00', 3600, 'y', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-10', 'work', 0, 0),
  (911, 2, 1, 981, '2026-11-12 08:00:00', '2026-11-12 10:00:00', 7200, 'Free', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-12', 'work', 0, 0),
  (912, 2, 1, 1, '2026-11-12 08:00:00', '2026-11-12 18:30:00', 37800, 'Works on a day off', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-12', 'work', 0, 0),
  (913, 2, 1, 1, '2026-11-17 08:00:00', '2026-11-17 12:00:00', 14400, 'Third week', 0, 'Europe/Berlin', 1, '2026-01-01 00:00:00', '2026-11-17', 'work', 0, 0),
  (914, 2, 1, 1, '2026-11-22 23:30:00', '2026-11-23 01:00:00', 5400, 'Night', 0, 'Europe/Berlin', 1, '2026-01-01 00:00:00', '2026-11-22', 'work', 0, 0),
  (915, 2, 2, 1, '2026-11-24 08:00:00', '2026-11-24 15:00:00', 25200, NULL, 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-24', 'work', 0, 0),
  (916, 3, 1, 1, '2026-11-03 08:00:00', '2026-11-03 09:00:00', 3600, 'Lead', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-03', 'work', 0, 0),
  (917, 3, 1, 1, '2026-11-10 08:00:00', '2026-11-10 09:00:00', 3600, 'Lead', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-10', 'work', 0, 0),
  (918, 981, 1, 1, '2026-11-10 08:00:00', '2026-11-10 09:00:00', 3600, 'Anna', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-10', 'work', 0, 0),
  (919, 1, 1, 1, '2026-11-04 08:00:00', '2026-11-04 09:00:00', 3600, 'Boss', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-11-04', 'work', 0, 0),
  (920, 2, 1, 1, '2026-12-28 08:00:00', '2026-12-28 16:00:00', 28800, 'Year', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-12-28', 'work', 0, 0),
  (921, 2, 1, 1, '2026-12-31 08:00:00', NULL, 0, 'Runs', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-12-31', 'work', 0, 0);
INSERT INTO kimai2_ext_approval (id, user_id, start_date, end_date, expected_duration, creation_date, actual_duration) VALUES
  (901, 2, '2026-11-02', '2026-11-08', 100000, '2026-11-09 08:00:00', 104000),
  (902, 2, '2026-11-09', '2026-11-15', 90000, '2026-11-16 08:00:00', 80000),
  (903, 2, '2026-11-09', '2026-11-15', 90000, '2026-11-17 08:00:00', 70000),
  (904, 3, '2026-11-02', '2026-11-08', 5400, '2026-11-09 09:00:00', 3600),
  (905, 2, '2026-11-16', '2026-11-22', 90000, '2026-11-23 08:00:00', 14400),
  (906, 2, '2026-11-23', '2026-11-29', 90000, '2026-11-30 08:00:00', 30600),
  (907, 1, '2026-11-02', '2026-11-08', 0, '2026-11-09 09:30:00', 3600),
  (908, 981, '2026-11-09', '2026-11-15', 0, '2026-11-16 09:30:00', 3600),
  (909, 2, DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 6 DAY), 90000, '2026-12-01 08:00:00', 0),
  (910, 2, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 7 DAY), DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 13 DAY), 90000, '2026-12-01 09:00:00', 0),
  (911, 3, '2026-11-16', '2026-11-22', 5400, '2026-11-23 09:00:00', 3600),
  (912, 983, '2026-11-16', '2026-11-22', 0, '2026-11-23 09:00:00', 0);
INSERT INTO kimai2_ext_approval_history (id, approval_id, user_id, status_id, date, message) VALUES
  (901, 901, 2, 3, '2026-11-09 08:00:00', NULL),
  (902, 901, 3, 1, '2026-11-09 10:00:00', NULL),
  (903, 902, 2, 3, '2026-11-16 08:00:00', NULL),
  (904, 902, 3, 2, '2026-11-16 09:00:00', 'Times are <b>wrong</b> & late'),
  (905, 902, 3, 4, '2026-11-16 09:00:02', ''),
  (906, 903, 2, 3, '2026-11-17 08:00:00', NULL),
  (907, 904, 3, 3, '2026-11-09 09:00:00', NULL),
  (908, 905, 2, 3, '2026-11-23 08:00:00', NULL),
  (909, 905, 1, 1, '2026-11-23 09:00:00', NULL),
  (910, 906, 2, 3, '2026-11-30 08:00:00', NULL),
  (911, 907, 1, 3, '2026-11-09 09:30:00', NULL),
  (912, 908, 981, 3, '2026-11-16 09:30:00', NULL),
  (913, 908, 3, 1, '2026-11-16 10:30:00', NULL),
  (914, 909, 2, 3, '2026-12-01 08:00:00', NULL),
  (915, 910, 2, 3, '2026-12-01 09:00:00', NULL),
  (916, 911, 3, 3, '2026-11-23 09:00:00', NULL),
  (917, 911, 1, 2, '2026-11-23 10:00:00', 'No'),
  (918, 911, 1, 4, '2026-11-23 10:00:02', ''),
  (919, 912, 983, 3, '2026-11-23 09:00:00', NULL);
INSERT INTO kimai2_ext_approval_workday_history (id, user_id, monday, tuesday, wednesday, thursday, friday, saturday, sunday, valid_till) VALUES
  (901, 2, 14400, 14400, 14400, 14400, 3600, 0, 0, '2026-11-03'), (902, 2, 28800, 28800, 28800, 28800, 27000, 0, 60, '2026-11-20'),
  (903, 3, 3600, 3600, 3600, 3600, 3600, 3600, 3600, '2026-11-10');
INSERT INTO kimai2_ext_approval_overtime_history (id, user_id, duration, apply_date) VALUES
  (901, 2, 7200, '2026-11-10'), (902, 2, -1800, '2026-01-05'), (903, 3, -7200, '2026-11-20');
DELETE FROM kimai2_configuration WHERE name LIKE 'approval.%';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('approval.workflow_start', '2026-11-02'),
  ('approval.customer_for_free_days', '981'),
  ('approval.meta_field_email_link_url', 'https://time.example.com/');
