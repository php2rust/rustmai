-- The lists, the calendar, the working times and the public holidays.
-- signs in
-- /en/holiday/absence
-- /en/holiday/absence/2026
-- /en/holiday/absence/2026?user=2
-- /en/holiday/absence/2026?user=3
-- /en/holiday/absence/2026?user=981
-- /en/holiday/absence/2026?user=983
-- /en/holiday/absence/2026?user=99999
-- /en/holiday/absence/2026?user=x
-- /en/holiday/absence/2027?user=2
-- /en/holiday/absence/2025?user=2
-- /en/holiday/absence/2024?user=2
-- /en/holiday/absence/1899
-- /en/holiday/absence/20266
-- /de/holiday/absence/2026?user=2
-- /fr/holiday/absence/2026
-- /en/holiday/absence/create
-- /en/holiday/absence/create?user=2
-- /en/holiday/absence/create?user=3
-- /de/holiday/absence/create
-- /en/holiday/absence/902/edit
-- /en/holiday/absence/901/edit
-- /en/holiday/absence/908/edit
-- /en/holiday/absence/910/edit
-- /en/holiday/absence/99999/edit
-- /en/holiday/absence/902/delete
-- /en/holiday/absence/901/delete
-- /en/holiday/absence/912/delete
-- /en/holiday/absence/2026/export
-- /en/holiday/absence/2026/export?user=2
-- /en/holiday/absence/2026/export?user=3
-- /de/holiday/absence/2026/export?user=2
-- /en/holiday/absence/2027/export?user=2
-- /en/holiday/absence/ics?user=2
-- /en/holiday/absence/ics?user=3
-- /en/holiday/absence-calendar
-- /en/holiday/absence-calendar/2026
-- /en/holiday/absence-calendar/2026/7
-- /en/holiday/absence-calendar/2026/12
-- /en/holiday/absence-calendar/2027/1
-- /en/holiday/absence-calendar/2026/13
-- /en/holiday/absence-calendar/2026/0
-- /en/holiday/absence-calendar/2026?team=981
-- /en/holiday/absence-calendar/2026/7?team=982
-- /en/holiday/absence-calendar/2026/7?team=99
-- /de/holiday/absence-calendar/2026/6
-- /en/holiday/calendar/absences
-- /en/holiday/calendar/absences?start=2026-06-01&end=2026-07-31
-- /en/holiday/calendar/absences?start=2026-06-01&end=2026-07-31&user=2
-- /en/holiday/calendar/absences?start=2026-06-01T00:00:00&end=2026-07-31T00:00:00
-- /en/holiday/calendar/absences?start=x&end=2026-07-31
-- /en/holiday/calendar/absences?start=2026-08-01&end=2026-07-31
-- /en/holiday/calendar/absences?start=2020-01-01&end=2026-07-31
-- /en/holiday/calendar/public-holidays
-- /en/holiday/calendar/public-holidays?start=2026-01-01&end=2026-12-31
-- /en/holiday/calendar/public-holidays?start=2026-01-01&end=2026-12-31&user=3
-- /en/holiday/working-times
-- /en/holiday/working-times/2026?user=2
-- /en/holiday/contract/edit
-- /en/holiday/contract/edit?user=2
-- /en/holiday/contract/edit?user=3
-- /en/holiday/working-times/2026/3/lock
-- /en/holiday/working-times/2026/3/lock?user=2
-- /en/holiday/working-times/2026/2/unlock?user=2
-- /en/holiday/working-times/2026/13/lock
-- /de/holiday/working-times/2026/2/unlock?user=2
-- /en/holiday/booking/create
-- /en/holiday/booking/create?user=2
-- /de/holiday/booking/create
-- /en/holiday/public-holidays
-- /en/holiday/public-holidays/2026
-- /en/holiday/public-holidays/2026?group=902
-- /en/holiday/public-holidays/2026?group=903
-- /en/holiday/public-holidays/2027?group=901
-- /en/holiday/public-holidays/2026?group=99
-- /de/holiday/public-holidays/2026?group=902
-- /en/holiday/public-holidays/group/create
-- /en/holiday/public-holidays/group/901/edit
-- /en/holiday/public-holidays/group/99/edit
-- /en/holiday/public-holidays/group/901/holiday/create
-- /en/holiday/public-holidays/group/901/import
-- /en/holiday/public-holidays/group/902/import
-- /en/holiday/public-holidays/holiday/904/edit
-- /en/holiday/public-holidays/holiday/902/delete
-- /en/holiday/public-holidays/group/902/delete
-- /en/holiday/public-holidays/holiday/99/delete
DELETE FROM kimai2_ext_holiday_booking;
DELETE FROM kimai2_ext_holiday_month_lock;
DELETE FROM kimai2_ext_holiday_ics_token;
DELETE FROM kimai2_ext_holiday_absence;
DELETE FROM kimai2_ext_holiday_ph_group;
DELETE FROM kimai2_configuration WHERE name LIKE 'holiday.%';
DELETE FROM kimai2_timesheet WHERE id BETWEEN 901 AND 999;
DELETE FROM kimai2_teams WHERE id IN (981, 982);
DELETE FROM kimai2_users WHERE id IN (981, 982, 983);
DELETE FROM kimai2_projects WHERE id = 981;
UPDATE kimai2_users SET alias = 'Wanda <b>Worker</b>', title = 'Dev & co', color = '#ff0000' WHERE id = 2;
INSERT INTO kimai2_users (id, username, email, password, enabled, roles, registration_date) VALUES
  (981, 'anna', 'anna@example.com', 'x', 1, '[]', '2026-01-01 00:00:00'),
  (982, 'Gone', 'gone@example.com', 'x', 0, '[]', '2026-01-01 00:00:00'),
  (983, 'zoe', 'zoe@example.com', 'x', 1, '[]', '2026-01-01 00:00:00');
INSERT INTO kimai2_teams (id, name, color) VALUES (981, 'Team & co', '#00aa00'), (982, 'Second team', NULL);
INSERT INTO kimai2_users_teams (id, user_id, team_id, teamlead) VALUES
  (981, 3, 981, 1), (982, 2, 981, 0), (983, 981, 981, 0), (984, 982, 981, 0), (985, 3, 982, 0), (986, 983, 982, 1);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (1, 'work_contract_type', 'day'), (1, 'work_monday', '28800'), (1, 'work_tuesday', '28800'), (1, 'work_wednesday', '28800'), (1, 'work_thursday', '28800'), (1, 'work_friday', '28800'), (1, 'work_saturday', '0'), (1, 'work_sunday', '0'), (1, 'public_holiday_group', '901'), (1, 'holidays', '30'), (1, 'work_start_day', NULL), (1, 'work_last_day', NULL),
  (2, 'work_contract_type', 'day'), (2, 'work_monday', '28800'), (2, 'work_tuesday', '28800'), (2, 'work_wednesday', '14400'), (2, 'work_thursday', '0'), (2, 'work_friday', '20000'), (2, 'work_saturday', '0'), (2, 'work_sunday', '0'), (2, 'public_holiday_group', '901'), (2, 'holidays', '25.5'), (2, 'work_start_day', NULL), (2, 'work_last_day', NULL),
  (3, 'work_contract_type', 'day'), (3, 'work_monday', '3600'), (3, 'work_tuesday', '0'), (3, 'work_wednesday', '0'), (3, 'work_thursday', '0'), (3, 'work_friday', '0'), (3, 'work_saturday', '0'), (3, 'work_sunday', '1800'), (3, 'public_holiday_group', '902'), (3, 'holidays', '12'), (3, 'work_start_day', '2026-03-16'), (3, 'work_last_day', '2026-11-15'),
  (981, 'work_contract_type', 'day'), (981, 'work_monday', '28800'), (981, 'work_tuesday', '28800'), (981, 'work_wednesday', '28800'), (981, 'work_thursday', '28800'), (981, 'work_friday', '28800'), (981, 'work_saturday', '0'), (981, 'work_sunday', '0'), (981, 'public_holiday_group', NULL), (981, 'holidays', NULL), (981, 'work_start_day', NULL), (981, 'work_last_day', NULL)
  ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities, timezone) VALUES
  (981, 1, 'Days off', 1, 0, 0, 1, 1, 'UTC');
INSERT INTO kimai2_ext_holiday_ph_group (id, name, country, region, ics_url, ics_from_year) VALUES
  (901, 'Bavaria <b>&</b> co', 'DE', 'BY', NULL, NULL),
  (902, 'Tokyo', 'JP', NULL, 'https://calendar.invalid/japan.ics', 2026),
  (903, 'Empty', NULL, NULL, NULL, NULL);
INSERT INTO kimai2_ext_holiday_public (id, holiday_group_id, holiday_date, name, half_day) VALUES
  (901, 901, '2026-01-01', 'New Year', 0),
  (902, 901, '2026-04-06', 'Easter <i>Monday</i>', 0),
  (903, 901, '2026-05-01', 'Labour Day', 0),
  (904, 901, '2026-12-24', 'Christmas Eve', 1),
  (905, 901, '2026-12-25', 'Christmas', 0),
  (906, 901, '2027-01-01', 'New Year', 0),
  (907, 901, '2027-01-06', 'Epiphany', 0),
  (908, 902, '2026-05-04', 'みどりの日', 0),
  (909, 902, '2026-11-03', '文化の日', 1),
  (910, 902, '2027-01-01', '元日', 0),
  (911, 901, '2026-06-04', 'Corpus Christi', 0);
INSERT INTO kimai2_ext_holiday_absence (id, user_id, approved_by_id, type, status, start_date, end_date, half_day, duration, comment, created_at, approved_at) VALUES
  (901, 2, 3, 'vacation', 'approved', '2026-06-01', '2026-06-14', 0, NULL, 'Summer <b>&</b> sea', '2026-05-01 08:00:00', '2026-05-02 08:00:00'),
  (902, 2, NULL, 'vacation', 'requested', '2026-07-06', '2026-07-08', 0, NULL, NULL, '2026-05-01 08:00:00', NULL),
  (903, 2, 1, 'sickness', 'approved', '2026-03-24', '2026-03-24', 1, NULL, 'Cold', '2026-03-24 08:00:00', NULL),
  (904, 2, 1, 'vacation', 'rejected', '2026-08-03', '2026-08-07', 0, NULL, 'No', '2026-05-01 08:00:00', NULL),
  (905, 2, 3, 'vacation', 'approved', '2026-12-28', '2027-01-08', 0, NULL, 'Two years', '2026-10-01 08:00:00', '2026-10-02 08:00:00'),
  (906, 2, NULL, 'time_off', 'new', '2026-09-07', '2026-09-07', 0, NULL, NULL, '2026-09-01 08:00:00', NULL),
  (907, 2, 3, 'time_off', 'approved', '2026-09-14', '2026-09-15', 0, 7200, '=SUM(A1)', '2026-09-01 08:00:00', '2026-09-02 08:00:00'),
  (908, 2, 1, 'sickness_relative', 'approved', '2026-10-05', '2026-10-06', 0, 14400, 'Child; "ill"', '2026-10-05 08:00:00', NULL),
  (909, 2, NULL, 'other', 'requested', '2027-02-01', '2027-02-03', 0, NULL, 'Move', '2026-12-05 08:00:00', NULL),
  (910, 3, 1, 'vacation', 'approved', '2026-04-05', '2026-04-20', 0, NULL, NULL, '2026-03-20 08:00:00', '2026-03-21 08:00:00'),
  (911, 3, NULL, 'vacation', 'requested', '2026-10-04', '2026-10-05', 0, NULL, 'Lead', '2026-09-20 08:00:00', NULL),
  (912, 981, NULL, 'vacation', 'requested', '2026-07-01', '2026-07-10', 0, NULL, 'Anna', '2026-06-20 08:00:00', NULL),
  (913, 981, 3, 'other', 'approved', '2026-07-15', '2026-07-15', 1, NULL, NULL, '2026-06-20 08:00:00', NULL),
  (914, 983, 1, 'vacation', 'approved', '2026-07-20', '2026-07-24', 0, NULL, 'Not in the team', '2026-06-20 08:00:00', NULL),
  (915, 1, NULL, 'vacation', 'requested', '2026-07-27', '2026-07-31', 0, NULL, NULL, '2026-06-20 08:00:00', NULL),
  (916, 2, 3, 'vacation', 'approved', '2025-07-07', '2025-07-18', 0, NULL, 'Last year', '2025-06-20 08:00:00', NULL);
INSERT INTO kimai2_ext_holiday_booking (id, user_id, created_by_id, kind, amount_seconds, amount_days, booking_date, comment, created_at) VALUES
  (901, 2, 1, 'time', 7200, 0, '2026-03-31', 'Extra', '2026-04-01 08:00:00'),
  (902, 2, 1, 'time', -1800, 0, '2026-04-30', 'Less', '2026-05-01 08:00:00'),
  (903, 2, 1, 'holiday', 0, -2.5, '2026-09-30', 'Paid out', '2026-10-01 08:00:00'),
  (904, 2, 1, 'holiday', 0, 1, '2026-01-31', 'Gift', '2026-02-01 08:00:00');
INSERT INTO kimai2_ext_holiday_month_lock (id, user_id, locked_by_id, year, month, locked_at) VALUES
  (901, 2, 1, 2026, 1, '2026-02-01 08:00:00'), (902, 2, 1, 2026, 2, '2026-03-01 08:00:00');
INSERT INTO kimai2_ext_holiday_ics_token (user_id, token) VALUES
  (2, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'), (3, 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb'), (982, 'cccccccccccccccccccccccccccccccccccccccccccccccc');
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, timezone, billable, modified_at, date_tz, category, internal_rate, exported) VALUES
  (901, 2, 1, 1, '2026-06-02 08:00:00', '2026-06-02 12:00:00', 14400, 'Works in the vacation', 0, 'UTC', 1, '2026-01-01 00:00:00', '2026-06-02', 'work', 0, 0),
  (902, 2, 1, 1, '2026-10-05 08:00:00', '2026-10-05 09:00:00', 3600, 'Absence (#908)', 0, 'UTC', 0, '2026-01-01 00:00:00', '2026-10-05', 'work', 0, 0);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES (902, 'holiday_absence_id', '908', 0);
