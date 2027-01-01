-- The data of Forecast with decisions of a user.
-- signs in
-- /en/admin/forecast-import
-- /en/admin/forecast-import/people
-- /en/admin/forecast-import/projects
-- /en/admin/forecast-import/tentative
-- /en/admin/forecast-import/preview
-- /en/admin/forecast-import/people/person/11
-- /en/admin/forecast-import/people/person/13
-- /en/admin/forecast-import/people/person/14
-- /en/admin/forecast-import/people/person/16
-- /en/admin/forecast-import/people/person/98
-- /en/admin/forecast-import/people/placeholder/21
-- /en/admin/forecast-import/people/placeholder/22
-- /en/admin/forecast-import/people/placeholder/11
-- /en/admin/forecast-import/people/person/11/row
-- /en/admin/forecast-import/people/placeholder/22/row
-- /en/admin/forecast-import/people/person/99/row
-- /en/admin/forecast-import/projects/41
-- /en/admin/forecast-import/projects/42
-- /en/admin/forecast-import/projects/43
-- /en/admin/forecast-import/projects/44
-- /en/admin/forecast-import/projects/45
-- /en/admin/forecast-import/projects/46
-- /en/admin/forecast-import/projects/47
-- /en/admin/forecast-import/projects/48
-- /en/admin/forecast-import/projects/49
-- /en/admin/forecast-import/projects/42/row
-- /en/admin/forecast-import/projects/45/row
-- /en/admin/forecast-import/projects/47/row
-- /en/admin/forecast-import/projects/49/row
-- /en/admin/forecast-import/projects/50/row
-- /en/admin/forecast-import/projects/99/row
-- /en/admin/forecast-import/projects/99
-- /en/admin/forecast-import/steps/read
-- /en/admin/forecast-import/steps/people
-- /en/admin/forecast-import/steps/projects
-- /en/admin/forecast-import/steps/tentative
-- /en/admin/forecast-import/steps/preview
-- /en/admin/forecast-import/steps/x
-- /de/admin/forecast-import
-- /de/admin/forecast-import/projects
-- /de/admin/forecast-import/preview
-- /sv/admin/forecast-import/people
-- /de/admin/forecast-import/projects/48
-- /en/admin/permissions
DELETE FROM kimai2_forecast_import_planning;
DELETE FROM kimai2_forecast_import_mapping;
DELETE FROM kimai2_forecast_import_token;
DELETE FROM kimai2_forecast_import_snapshot;
DELETE FROM kimai2_planned_activities;
DELETE FROM kimai2_planner_reservations;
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
  (917, 3, '2026-05-04', '2026-05-05', NULL, 4, NULL, NULL, NULL, 981, 981, 0, 0, NULL);
INSERT INTO kimai2_forecast_import_snapshot (id, account_id, fetched_at, payload) VALUES (901, '123456', '2026-04-20 10:15:30', '{"account_id": "123456", "begin": "2026-04-27", "end": "2026-07-31", "fetched_at": "2026-04-20T10:15:30+00:00", "people": [{"id": 11, "first_name": "Wanda", "last_name": "Worker", "email": "WORKER@example.com ", "archived": false, "weekly_capacity": 144000, "working_days": {"monday": true, "tuesday": true, "wednesday": true, "thursday": true, "friday": true, "saturday": false, "sunday": false}, "roles": []}, {"id": 12, "first_name": "Lee", "last_name": "Lead", "email": "lead@example.com", "archived": false, "weekly_capacity": 100000, "working_days": {"monday": true, "tuesday": true, "wednesday": false, "thursday": true, "friday": false, "saturday": false, "sunday": false}, "roles": []}, {"id": 13, "first_name": "Nobody", "last_name": "<Here>", "email": "nobody@example.com", "archived": true, "weekly_capacity": 144000, "working_days": {"monday": true, "tuesday": true, "wednesday": true, "thursday": true, "friday": true, "saturday": false, "sunday": false}, "roles": []}, {"id": 14, "first_name": "No", "last_name": "Mail", "email": null, "archived": false, "weekly_capacity": null, "working_days": {"monday": true, "tuesday": true, "wednesday": true, "thursday": true, "friday": true, "saturday": false, "sunday": false}, "roles": []}, {"id": 15, "first_name": "Boss", "last_name": "Å", "email": "boss@example.com", "archived": false, "weekly_capacity": null, "working_days": {"monday": false, "tuesday": true, "wednesday": false, "thursday": false, "friday": false, "saturday": true, "sunday": false}, "roles": []}, {"id": 16, "first_name": "Idle", "last_name": "One", "email": "idle@example.com", "archived": false, "weekly_capacity": 144000, "working_days": {"monday": true, "tuesday": true, "wednesday": true, "thursday": true, "friday": true, "saturday": false, "sunday": false}, "roles": []}], "placeholders": [{"id": 21, "name": "Developer & co", "archived": false}, {"id": 22, "name": "Designer", "archived": true}], "clients": [{"id": 31, "name": "Blue & <b>bold</b>"}, {"id": 32, "name": "Ångström Söhne AB"}, {"id": 33, "name": "Tokyo Trading"}], "projects": [{"id": 41, "name": "Alpha", "client_id": 31, "tags": ["billable", "Maybe"], "archived": false, "notes": null, "code": null}, {"id": 42, "name": "Website redesign", "client_id": 32, "tags": ["tentative"], "archived": false, "notes": "Notes of the project\\nsecond line", "code": null}, {"id": 43, "name": "Time Off", "client_id": null, "tags": [], "archived": false, "notes": null, "code": null}, {"id": 44, "name": " support & CALLS ", "client_id": null, "tags": [], "archived": false, "notes": null, "code": null}, {"id": 45, "name": "Something else entirely", "client_id": 33, "tags": ["xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"], "archived": true, "notes": " ", "code": null}, {"id": 46, "name": "東京 Office", "client_id": 33, "tags": ["billable"], "archived": false, "notes": null, "code": null}, {"id": 47, "name": "Beta", "client_id": 31, "tags": ["Maybe"], "archived": false, "notes": "A <i>note</i> long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long long ", "code": null}, {"id": 48, "name": "Gamma", "client_id": null, "tags": [], "archived": false, "notes": null, "code": null}, {"id": 49, "name": "Alph", "client_id": 31, "tags": [], "archived": false, "notes": null, "code": null}], "assignments": [{"id": 1001, "project_id": 41, "start_date": "2026-04-20", "end_date": "2026-05-12", "allocation": 14400, "person_id": 11, "placeholder_id": null, "notes": "First part", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1002, "project_id": 42, "start_date": "2026-05-04", "end_date": "2026-05-06", "allocation": 28800, "person_id": 11, "placeholder_id": null, "notes": " Notes of the project ", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1003, "project_id": 43, "start_date": "2026-05-13", "end_date": "2026-05-15", "allocation": null, "person_id": 11, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1004, "project_id": 43, "start_date": "2026-05-18", "end_date": "2026-05-18", "allocation": 7200, "person_id": 11, "placeholder_id": null, "notes": "Dentist", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1005, "project_id": 44, "start_date": "2026-05-19", "end_date": "2026-05-22", "allocation": 3600, "person_id": 11, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1006, "project_id": 45, "start_date": "2026-06-01", "end_date": "2026-06-02", "allocation": 10000, "person_id": 12, "placeholder_id": null, "notes": "Same", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1007, "project_id": 46, "start_date": "2026-06-01", "end_date": "2026-06-12", "allocation": 18000, "person_id": 12, "placeholder_id": null, "notes": null, "active_on_days_off": true, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1008, "project_id": 47, "start_date": "2026-06-03", "end_date": "2026-06-16", "allocation": null, "person_id": 12, "placeholder_id": null, "notes": "Same", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1009, "project_id": 41, "start_date": "2026-05-25", "end_date": "2026-05-29", "allocation": 100000, "person_id": 15, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1010, "project_id": 41, "start_date": "2026-06-06", "end_date": "2026-06-07", "allocation": 3600, "person_id": 15, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1011, "project_id": 42, "start_date": "2026-06-08", "end_date": "2026-06-20", "allocation": null, "person_id": 15, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1012, "project_id": 41, "start_date": "2026-06-01", "end_date": "2026-06-05", "allocation": 7200, "person_id": 13, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1013, "project_id": 46, "start_date": "2026-06-01", "end_date": "2026-06-05", "allocation": 7200, "person_id": 14, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1014, "project_id": 41, "start_date": "2026-06-01", "end_date": "2026-06-05", "allocation": 7200, "person_id": null, "placeholder_id": 21, "notes": "note nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1015, "project_id": 47, "start_date": "2026-06-01", "end_date": "2026-06-05", "allocation": 7200, "person_id": null, "placeholder_id": 22, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1016, "project_id": 43, "start_date": "2026-06-19", "end_date": "2026-06-19", "allocation": null, "person_id": null, "placeholder_id": null, "notes": "Midsummer", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1017, "project_id": 43, "start_date": "2026-12-24", "end_date": "2027-01-06", "allocation": null, "person_id": null, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1018, "project_id": 48, "start_date": "2026-07-20", "end_date": "2026-08-20", "allocation": 0, "person_id": 11, "placeholder_id": null, "notes": "x", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1019, "project_id": 99, "start_date": "2026-07-01", "end_date": "2026-07-02", "allocation": 3600, "person_id": 98, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1020, "project_id": 49, "start_date": "2026-07-25", "end_date": "2026-07-26", "allocation": 3600, "person_id": 11, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1021, "project_id": 48, "start_date": "2026-09-01", "end_date": "2026-09-02", "allocation": 3600, "person_id": 11, "placeholder_id": null, "notes": null, "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1022, "project_id": 41, "start_date": "2026-07-06", "end_date": "2026-07-10", "allocation": 3600, "person_id": 11, "placeholder_id": null, "notes": "First part", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1023, "project_id": 41, "start_date": "2026-07-13", "end_date": "2026-07-14", "allocation": 3601, "person_id": 11, "placeholder_id": null, "notes": "Third", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}, {"id": 1024, "project_id": 41, "start_date": "2026-07-15", "end_date": "2026-07-15", "allocation": 3601, "person_id": 11, "placeholder_id": null, "notes": "Fourth", "active_on_days_off": false, "updated_at": "2026-04-02T10:00:00.000Z"}]}');
INSERT INTO kimai2_forecast_import_mapping (id, kind, forecast_key, action, user_id, customer_id, project_id, with_project, updated_at, reservation_id, comment) VALUES
  (901, 'person', '13', 'user', 3, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (902, 'person', '14', 'skip', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (903, 'placeholder', '21', 'user', 2, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (904, 'project', '41', 'work', NULL, 981, 981, 1, '2026-04-01 00:00:00', NULL, 'Typed <comment>
First part'),
  (905, 'project', '46', 'work', NULL, 2, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (906, 'project', '47', 'work', NULL, 981, NULL, 1, '2026-04-01 00:00:00', NULL, NULL),
  (907, 'project', '48', 'reservation', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', 903, 'Old'),
  (908, 'project', '49', 'reservation', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', 999, 'Gone reservation'),
  (909, 'tag', 'Maybe', 'tentative', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (910, 'tag', 'billable', 'skip', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL),
  (911, 'tag', 'Gone tag', 'tentative', NULL, NULL, NULL, 0, '2026-04-01 00:00:00', NULL, NULL);
