-- The planner with its activities, its reserved time and its calendar.
-- signs in
-- /en/planner
-- /en/planner/week/2026-05-04
-- /en/planner/week/2026-05-18?weeks=1
-- /en/planner/week/2026-05-18
-- /en/planner/week/2026-05-20?weeks=2
-- /en/planner/week/2026-04-27?weeks=8
-- /en/planner/week/2026-05-04?weeks=3
-- /en/planner/week/2026-05-04?weeks=4
-- /en/planner/week/x?weeks=1
-- /en/planner/week/2025-12-29?weeks=2
-- /en/planner/week/2026-05-04?planning=tentative
-- /en/planner/week/2026-05-04?planning=confirmed
-- /en/planner/week/2026-05-04?planning=x
-- /en/planner/week/2026-05-04?orderBy=free&order=ASC
-- /en/planner/week/2026-05-04?orderBy=free&order=DESC
-- /en/planner/week/2026-05-04?orderBy=username&order=DESC
-- /en/planner/week/2026-05-04?searchTerm=lead
-- /en/planner/week/2026-05-04?users[]=2
-- /en/planner/week/2026-05-04?teams[]=981
-- /en/planner/week/2026-05-04?teams[]=982&users[]=3
-- /de/planner/week/2026-05-04?weeks=2
-- /fr/planner/week/2026-05-04?weeks=2
-- /en/planner/combinations/0
-- /en/planner/combinations/1
-- /en/planner/combinations/2
-- /en/planner/combinations/3
-- /en/planner/combinations/99999
-- /en/planner/activity/create
-- /en/planner/activity/create?user=2&date=2026-05-04&end=2026-05-06
-- /en/planner/activity/create?user=3&date=2026-05-04&end=2026-05-01
-- /en/planner/activity/create?user=99999&date=x&end=x
-- /en/planner/activity/create?date=2026-05-04&off=1
-- /en/planner/activity/create?date=2026-05-04&reservation=901
-- /en/planner/activity/create?date=2026-05-04&reservation=903&project=981
-- /en/planner/activity/create?date=2026-05-04&project=983
-- /en/planner/activity/create?date=2026-05-04&project=99999&customer=982
-- /de/planner/activity/create?date=2026-05-04
-- /en/planner/activity/901/edit
-- /en/planner/activity/901/edit?date=2026-05-01
-- /en/planner/activity/902/edit
-- /en/planner/activity/904/edit
-- /en/planner/activity/905/edit
-- /en/planner/activity/906/edit
-- /en/planner/activity/907/edit
-- /en/planner/activity/908/edit
-- /en/planner/activity/909/edit
-- /en/planner/activity/912/edit
-- /en/planner/activity/913/edit
-- /en/planner/activity/916/edit
-- /en/planner/activity/918/edit
-- /en/planner/activity/99999/edit
-- /en/planner/activity/901/delete
-- /en/planner/activity/902/delete
-- /en/planner/activity/903/delete?date=2026-05-01
-- /en/planner/activity/916/delete
-- /en/planner/activity/99999/delete
-- /en/planner/project/981/confirm-tentative
-- /en/planner/project/982/confirm-tentative
-- /en/planner/project/982/confirm-tentative?date=2026-05-01
-- /de/planner/project/982/confirm-tentative?date=x
-- /en/planner/project/983/confirm-tentative
-- /en/planner/project/99999/confirm-tentative
-- /en/admin/planner/reserved-time
-- /en/admin/planner/reserved-time/create
-- /en/admin/planner/reserved-time/901/edit
-- /en/admin/planner/reserved-time/902/edit
-- /en/admin/planner/reserved-time/903/edit
-- /en/admin/planner/reserved-time/99999/edit
-- /en/planner/calendar
-- /de/planner/calendar
-- /en/admin/system-config/edit/planner
-- /en/admin/system-config/edit/planner_calendar
-- /de/admin/system-config/
-- /en/admin/permissions
-- /en/profile/boss/prefs
-- /en/profile/worker/prefs
-- /en/profile/lead/prefs
-- /de/profile/lead/prefs
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, color) VALUES
  (981, 'Blue & <b>bold</b>', 1, 'DE', 'EUR', 'Europe/Berlin', '#3987e5'), (982, 'No color', 1, 'DE', 'EUR', 'Europe/Berlin', NULL);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, color, start, end, timezone, budget_type, billable, global_activities) VALUES
  (981, 981, 'Alpha </script><!--<script>', 1, 1000, 36000, '#2a78d6', NULL, NULL, 'Europe/Berlin', NULL, 1, 1),
  (982, 981, 'Beta', 1, 500, 7200, NULL, NULL, NULL, 'Europe/Berlin', 'month', 1, 1),
  (983, 982, 'Gamma', 1, 0, 0, '#2a78d7', NULL, NULL, NULL, NULL, 1, 1);
INSERT INTO kimai2_teams (id, name) VALUES (981, 'Led by lead'), (982, 'Others');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (3, 981, 1), (2, 981, 0), (1, 982, 1), (2, 982, 0);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (983, 982);
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (2, 'work_contract_type', 'day'), (2, 'work_monday', '28800'), (2, 'work_tuesday', '28800'), (2, 'work_wednesday', '28800'), (2, 'work_thursday', '28800'), (2, 'work_friday', '21600'), (2, 'work_saturday', '0'), (2, 'work_sunday', '0'),
  (3, 'work_contract_type', 'day'), (3, 'work_monday', '14400'), (3, 'work_tuesday', '14400'), (3, 'work_wednesday', '0'), (3, 'work_thursday', '27000'), (3, 'work_friday', '0'), (3, 'work_saturday', '0'), (3, 'work_sunday', '0'),
  (3, 'planner_holiday_calendar', ' gb-eng ')
  ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_configuration (name, value) VALUES ('planner.holiday_calendar', 'SE'), ('planner.holiday_observances', 'walpurgisEve, midsummerEve');
INSERT INTO kimai2_planner_reservations (id, name, color, archived, position) VALUES
  (901, 'Support & calls', '#8e44ad', 0, 1), (902, 'Admin', NULL, 0, 0), (903, 'Old', '#123456', 1, 2);
INSERT INTO kimai2_planned_activities (id, user_id, date_begin, date_end, title, hours_per_day, color, comment, recurrence_group, customer_id, project_id, time_off, tentative, reservation_id) VALUES
  (901, 2, '2026-04-27', '2026-05-08', NULL, 6, NULL, 'A note with "quotes" & <b>tags</b>', NULL, 981, 981, 0, 0, NULL),
  (902, 2, '2026-04-29', '2026-04-29', NULL, 2.5, '#ff0000', NULL, 'group1', 981, 982, 0, 0, NULL),
  (903, 2, '2026-05-06', '2026-05-06', NULL, 2.5, '#ff0000', NULL, 'group1', 981, 982, 0, 0, NULL),
  (904, 2, '2026-05-13', '2026-05-13', NULL, 2.5, '#ff0000', '', 'group1', 981, 982, 0, 0, NULL),
  (905, 2, '2026-05-11', '2026-05-12', NULL, NULL, NULL, NULL, NULL, NULL, NULL, 1, 0, NULL),
  (906, 2, '2026-05-14', '2026-05-14', NULL, 3, NULL, 'Dentist', NULL, NULL, NULL, 1, 0, NULL),
  (907, 2, '2026-05-15', '2026-05-15', NULL, 4, NULL, NULL, NULL, 982, NULL, 0, 1, NULL),
  (908, 2, '2026-05-16', '2026-05-17', NULL, 5, NULL, 'Weekend work', NULL, 982, 983, 0, 0, NULL),
  (909, 2, '2026-05-18', '2026-05-20', NULL, 1, NULL, NULL, NULL, NULL, NULL, 0, 0, 901),
  (910, 2, '2026-05-21', '2026-05-22', NULL, 1, NULL, NULL, NULL, NULL, NULL, 0, 0, 901),
  (911, 2, '2026-05-18', '2026-05-18', NULL, 1, NULL, NULL, NULL, NULL, NULL, 0, 0, 902),
  (912, 2, '2026-05-19', '2026-05-19', NULL, 1, NULL, NULL, NULL, NULL, NULL, 0, 0, 903),
  (913, 2, '2026-05-20', '2026-05-20', 'Legacy title', 1.25, NULL, NULL, NULL, NULL, NULL, 0, 0, NULL),
  (914, 2, '2026-05-21', '2026-05-23', NULL, 9, NULL, NULL, NULL, 981, 981, 0, 0, NULL),
  (915, 2, '2026-05-22', '2026-05-22', NULL, 1, NULL, NULL, NULL, 981, 981, 0, 0, NULL),
  (916, 3, '2026-04-30', '2026-06-20', NULL, 4, NULL, NULL, NULL, 981, 982, 0, 1, NULL),
  (917, 3, '2026-05-04', '2026-05-05', NULL, 4, NULL, NULL, NULL, 981, 981, 0, 0, NULL),
  (918, 1, '2026-05-04', '2026-05-04', NULL, 2, NULL, NULL, NULL, 1, 1, 0, 0, NULL),
  (919, 2, CURRENT_DATE + INTERVAL 1 DAY, CURRENT_DATE + INTERVAL 20 DAY, NULL, 3, NULL, NULL, NULL, 981, 982, 0, 1, NULL),
  (920, 3, CURRENT_DATE - INTERVAL 3 DAY, CURRENT_DATE + INTERVAL 3 DAY, NULL, 3, NULL, NULL, NULL, 981, 982, 0, 1, NULL),
  (921, 1, CURRENT_DATE, CURRENT_DATE, NULL, 7, NULL, NULL, NULL, 981, 982, 0, 1, NULL);
INSERT INTO kimai2_planner_calendar_tokens (id, user_id, token, hashed, include_comments) VALUES
  (901, 2, '00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff', 0, 1),
  (902, 3, 'aa00000000000000000000000000000000000000000000000000000000000001', 1, NULL);
