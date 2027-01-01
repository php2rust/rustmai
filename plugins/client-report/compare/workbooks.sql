-- The PDF files.
-- /en/work-report/pdf?begin=2026-05-01&end=2026-05-31
-- /en/work-report/pdf?begin=2026-05-04&end=2026-05-08&users=2
-- /en/work-report/pdf?begin=2026-05-01&end=2026-05-31&users=zo%C3%AB.w&customers=1&tags=901,1&billable=1
-- /en/work-report/pdf?begin=2026-05-01&end=2026-06-15
-- /en/work-report/pdf?begin=2025-05-01&end=2025-05-02
-- /en/work-report/pdf?begin=2026-05-01&end=2026-05-31&users=x
-- /en/work-report/pdf?begin=2026-05-01&end=2026-05-31&teams=901&projects=901&activities=1&billable=0
-- /pl/work-report/pdf?begin=2026-05-01&end=2026-05-31
-- /api/work-report/pdf?begin=2026-05-01&end=2026-05-31
-- /api/work-report/pdf?locale=pl&begin=2026-05-04&end=2026-05-08
-- /api/work-report/pdf?locale=de&period=today
-- /api/work-report/pdf?users=x
-- /share/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/pdf
-- /share/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/pdf
-- /share/cccccccccccccccccccccccccccccccc/pdf
-- /share/dddddddddddddddddddddddddddddddd/pdf
-- /share/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee/pdf
-- /share/ffffffffffffffffffffffffffffffff/pdf
-- /share/11111111111111111111111111111111/pdf
-- /share/22222222222222222222222222222222/pdf
-- /share/33333333333333333333333333333333/pdf
-- /share/44444444444444444444444444444444/pdf
DELETE FROM kimai2_shared_reports;
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (901, 'zoë.w', 'zoe@example.com', 'x', 'Zoë "W" <b>, Ärger & Söhne', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (902, 'gone', 'gone@example.com', 'x', '', 0, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (903, '42', 'number@example.com', 'x', 'adam', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (901, 'Ä <team>'), (902, 'Second'), (903, 'Not led'), (904, 'Empty');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 901, 0), (3, 901, 1), (901, 902, 0), (3, 902, 1), (902, 902, 0), (3, 903, 0), (1, 903, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES
  (901, 1, 'Zürich "one" <b>', 1, 0, 0, 1, 1), (902, 2, 'apple', 1, 0, 0, 1, 1), (903, 1, 'Of another team', 1, 0, 0, 1, 1), (904, 1, 'hidden', 0, 0, 0, 1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (903, 903);
INSERT INTO kimai2_tags (id, name, visible, color) VALUES (901, '東京 & <tag>', 1, '#ff0000'), (902, '77', 0, NULL);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, fixed_rate, hourly_rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (901, 2, 1, 901, '2026-05-04 08:00:00', '2026-05-04 10:30:59', 9059, '  Text <b>\nsecond line & more  ', 100.555, NULL, 40, 0, 'UTC', 50.5, 1, 'work', NULL, '2026-05-04', 0),
  (902, 2, 2, 1, '2026-05-04 10:00:00', '2026-05-04 12:00:00', 7200, NULL, 80, 80, NULL, 1, 'UTC', NULL, 0, 'work', NULL, '2026-05-04', 0),
  (903, 2, 1, 902, '2026-05-04 11:00:00', '2026-05-04 11:30:00', 1800, '', 20, NULL, 40, 0, 'UTC', 10, 1, 'work', NULL, '2026-05-04', 0),
  (904, 3, 1, 901, '2026-05-05 06:00:00', '2026-05-05 18:30:00', 45000, 'A long day, with a description that is longer than eighty characters for the list of the warnings', 500, NULL, 40, 0, 'UTC', 250, 1, 'work', NULL, '2026-05-05', 0),
  (905, 3, 3, 2, '2026-05-05 22:00:00', '2026-05-06 02:00:00', 14400, 'Night', 160, NULL, 40, 0, 'UTC', 80, 1, 'work', NULL, '2026-05-05', 0),
  (906, 901, 1, 1, '2026-05-06 20:00:00', '2026-05-07 00:00:00', 14400, 'Until midnight', 0, NULL, NULL, 0, 'UTC', 0, 1, 'work', NULL, '2026-05-06', 0),
  (907, 902, 1, 902, '2026-05-09 09:00:00', '2026-05-09 10:00:00', 3600, 'Saturday', 40, NULL, 40, 0, 'Asia/Tokyo', 20, 1, 'work', NULL, '2026-05-09', 0),
  (908, 1, 1, 903, '2026-05-10 09:00:00', '2026-05-10 10:00:00', 3600, 'Sunday', 40, NULL, 40, 0, 'America/New_York', 20, 0, 'work', NULL, '2026-05-10', 0),
  (909, 903, 1, 904, '2026-05-31 23:30:00', '2026-06-01 00:30:00', 3600, 'End of the month', 40, NULL, 40, 0, 'UTC', 20, 1, 'work', NULL, '2026-05-31', 0),
  (910, 1, 1, 1, '2026-05-10 12:00:00', '2026-05-10 12:00:00', 0, 'Nothing', 0, NULL, 40, 0, 'UTC', 0, 1, 'work', NULL, '2026-05-10', 0);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, billable, category, date_tz, `break`) VALUES
  (911, 901, 1, 1, '2026-05-08 09:00:00', NULL, NULL, 'Still <runs>', 0, 0, 'UTC', 1, 'work', '2026-05-08', 0);
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) VALUES (901, 901), (901, 1), (903, 901), (905, 902), (907, 1);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES (901, 'place', 'Köln', 1), (901, 'secret', 'x', 0), (903, '12', NULL, 1);
INSERT INTO kimai2_shared_reports (id, token, title, customer_id, project_id, date_start, date_end, show_non_billable, locale, created_by, created_at, expires_at, revoked_at, views, last_view_at) VALUES
  (901, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', NULL, NULL, 901, '2026-05-01', '2026-05-31', 1, 'en', 1, '2026-06-01 08:00:00', NULL, NULL, 0, NULL),
  (902, 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 'Maj <b> & więcej', 1, NULL, '2026-05-01', '2026-05-31', 1, 'pl', 3, '2026-06-02 08:00:00', '2999-12-31', NULL, 3, '2026-06-03 23:30:00'),
  (903, 'cccccccccccccccccccccccccccccccc', NULL, 1, NULL, '2026-05-01', '2026-05-31', 1, 'en', 1, '2026-06-03 08:00:00', NULL, '2026-06-04 09:00:00', 1, '2026-06-03 09:00:00'),
  (904, 'dddddddddddddddddddddddddddddddd', NULL, NULL, 1, '2026-05-01', '2026-05-31', 0, 'en', NULL, '2026-06-04 08:00:00', '2026-06-05', NULL, 0, NULL),
  (905, 'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee', 'No times', NULL, 2, '2025-01-01', '2025-01-02', 1, 'en', 2, '2026-06-05 08:00:00', NULL, NULL, 0, NULL),
  (906, 'ffffffffffffffffffffffffffffffff', 'Both', 2, 901, '2026-05-04', '2026-05-05', 0, 'pl', 902, '2026-06-06 08:00:00', NULL, NULL, 0, NULL),
  (907, '11111111111111111111111111111111', NULL, 2, NULL, '2026-05-01', '2026-05-31', 0, 'xx', NULL, '2026-06-07 08:00:00', NULL, NULL, 0, NULL),
  (908, '22222222222222222222222222222222', NULL, NULL, NULL, '2026-05-01', '2026-05-31', 1, 'en', 1, '2026-06-08 08:00:00', NULL, NULL, 0, NULL),
  (909, '33333333333333333333333333333333', 'Filters', 1, NULL, '2026-03-01', '2026-05-31', 1, 'en', 1, '2026-06-09 08:00:00', NULL, NULL, 0, NULL),
  (910, '44444444444444444444444444444444', 'Tags', NULL, 901, '2026-05-01', '2026-05-31', 1, 'en', 1, '2026-06-10 08:00:00', NULL, NULL, 0, NULL);
INSERT INTO kimai2_shared_reports_users (shared_report_id, user_id) VALUES (909, 2), (909, 3);
INSERT INTO kimai2_shared_reports_activities (shared_report_id, activity_id) VALUES (909, 1);
INSERT INTO kimai2_shared_reports_excluded_projects (shared_report_id, project_id) VALUES (902, 903), (909, 901), (909, 904);
INSERT INTO kimai2_shared_reports_tags (shared_report_id, tag_id) VALUES (910, 901), (910, 902);
