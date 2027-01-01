-- Projects with the box for the planning.
INSERT INTO kimai2_configuration (name, value) VALUES ('happiness.retainer.user', 'lead') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_configuration (name, value) VALUES ('happiness.retainer.activity_id', '1') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone) VALUES
  (901, '12', 1, 'SE', 'SEK', 'Europe/Stockholm'),
  (902, 'Zoo', 0, 'SE', 'SEK', 'Europe/Stockholm');
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities, end) VALUES
  (901, 1, 'Retainer', 1, 0, 0, 1, 1, NULL),
  (902, 1, 'Fixed price', 1, 100, 36000, 1, 1, NULL),
  (903, 901, 'Retainer without a start', 1, 0, 7200, 1, 1, NULL),
  (904, 902, 'Of a hidden customer', 1, 0, 0, 1, 1, NULL),
  (905, 901, 'Ended', 1, 0, 7200, 1, 1, '2026-01-01'),
  (906, 2, 'Small <budget>', 1, 0, 60, 1, 0, '2099-01-01'),
  (907, 901, 'Later', 1, 0, 0, 1, 1, NULL),
  (908, 901, 'No longer a retainer', 1, 0, 0, 1, 1, NULL);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES
  (901, 'happiness_retainer', '1', 1),
  (901, 'happiness_retainer_hours', '10.5', 1),
  (901, 'happiness_retainer_start', '2026-01', 1),
  (901, 'happiness_retainer_text', 'Saldo {closing}\n{month}: {hours} {logged} {opening} {adjustment}', 1),
  (903, 'happiness_retainer', 'yes', 1),
  (903, 'happiness_retainer_hours', 'x', 1),
  (904, 'happiness_retainer', ' TRUE ', 1),
  (904, 'happiness_retainer_start', ' 2026-11 ', 1),
  (907, 'happiness_retainer', 'on', 1),
  (907, 'happiness_retainer_hours', '2', 1),
  (907, 'happiness_retainer_start', '2099-01', 1),
  (908, 'happiness_retainer', '0', 1),
  (908, 'happiness_retainer_start', '2026-13', 1);
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, billable) VALUES
  (901, NULL, 'FAKTURERAS ej', 1, 0, 0, 1),
  (902, NULL, 'Hidden', 0, 0, 0, 1);
INSERT INTO kimai2_happiness_retainer_adjustments (project_id, month, hours) VALUES
  (901, '2026-03', -4.25), (901, '2026-05', 0), (901, '2025-01', 7), (904, '2026-12', 3);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES
  (901, 2, 1, 901, '2026-01-05 08:00:00', '2026-01-05 10:15:00', TIMESTAMPDIFF(SECOND, '2026-01-05 08:00:00', '2026-01-05 10:15:00'), 'First', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-05', 0),
  (902, 3, 1, 901, '2026-01-31 23:30:00', '2026-02-01 00:30:00', TIMESTAMPDIFF(SECOND, '2026-01-31 23:30:00', '2026-02-01 00:30:00'), 'Next month in Tokyo', 10.5, 0, 'Asia/Tokyo', 3.25, 1, 'work', '2026-02-01', 0),
  (903, 2, 901, 901, '2026-01-06 08:00:00', '2026-01-06 18:00:00', TIMESTAMPDIFF(SECOND, '2026-01-06 08:00:00', '2026-01-06 18:00:00'), 'Does not count', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-06', 0),
  (904, 2, 1, 901, '2026-03-05 08:00:00', '2026-03-05 22:00:00', TIMESTAMPDIFF(SECOND, '2026-03-05 08:00:00', '2026-03-05 22:00:00'), 'Too much', 10.5, 0, 'UTC', 3.25, 0, 'work', '2026-03-05', 0),
  (905, 2, 1, 901, '2025-12-31 08:00:00', '2025-12-31 10:00:00', TIMESTAMPDIFF(SECOND, '2025-12-31 08:00:00', '2025-12-31 10:00:00'), 'Before the start', 10.5, 0, 'UTC', 3.25, 1, 'work', '2025-12-31', 0),
  (906, 1, 1, 901, '2026-04-06 08:00:00', NULL, NULL, 'Runs', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-04-06', 0),
  (907, 1, 1, 902, '2026-03-23 08:00:00', '2026-03-23 12:00:01', TIMESTAMPDIFF(SECOND, '2026-03-23 08:00:00', '2026-03-23 12:00:01'), 'Week
of <b>March</b>', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-23', 0),
  (908, 2, 1, 902, '2026-03-24 08:00:00', '2026-03-24 20:00:00', TIMESTAMPDIFF(SECOND, '2026-03-24 08:00:00', '2026-03-24 20:00:00'), NULL, 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-24', 0),
  (909, 3, 1, 902, '2026-01-10 08:00:00', '2026-01-10 09:00:00', TIMESTAMPDIFF(SECOND, '2026-01-10 08:00:00', '2026-01-10 09:00:00'), 'Long ago', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-10', 0),
  (910, 2, 1, 906, '2026-03-24 08:00:30', '2026-03-24 08:02:00', TIMESTAMPDIFF(SECOND, '2026-03-24 08:00:30', '2026-03-24 08:02:00'), 'Over the budget', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-24', 0),
  (911, 2, 902, 1, '2026-03-25 08:00:00', '2026-03-25 09:07:00', TIMESTAMPDIFF(SECOND, '2026-03-25 08:00:00', '2026-03-25 09:07:00'), 'Hidden activity', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-25', 0),
  (912, 2, 1, 904, '2026-12-01 08:00:00', '2026-12-01 09:00:00', TIMESTAMPDIFF(SECOND, '2026-12-01 08:00:00', '2026-12-01 09:00:00'), 'Of a hidden customer', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-01', 0),
  (913, 1, 1, 907, '2026-03-29 23:59:59', '2026-03-30 01:00:00', TIMESTAMPDIFF(SECOND, '2026-03-29 23:59:59', '2026-03-30 01:00:00'), 'On Sunday', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-29', 0),
  (914, 2, 1, 908, '2026-03-26 08:00:00', '2026-03-26 09:00:00', TIMESTAMPDIFF(SECOND, '2026-03-26 08:00:00', '2026-03-26 09:00:00'), 'Not billable', 10.5, 0, 'UTC', 3.25, 0, 'work', '2026-03-26', 0);
UPDATE kimai2_projects SET end = '2026-05-20' WHERE id = 906;
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES
  (1, 'happiness_monthly_planning', '1', 1),
  (2, 'happiness_monthly_planning', '1', 1),
  (3, 'happiness_monthly_planning', '1', 1),
  (901, 'happiness_monthly_planning', '1', 1),
  (902, 'happiness_monthly_planning', 'on', 1),
  (903, 'happiness_monthly_planning', '0', 1),
  (904, 'happiness_monthly_planning', '1', 1),
  (905, 'happiness_monthly_planning', '1', 1),
  (906, 'happiness_monthly_planning', '1', 1);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES
  (9801, 3, 1, 1, '2026-04-01 05:00:00', '2026-04-01 06:00:00', TIMESTAMPDIFF(SECOND, '2026-04-01 05:00:00', '2026-04-01 06:00:00'), 'Projektledning: Planeringsarbete för månaden, kontroll av Security status, genomgång av webbplatsens hälsa', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-04-01', 0),
  (9802, 3, 1, 902, '2026-04-01 05:00:00', '2026-04-01 06:00:00', TIMESTAMPDIFF(SECOND, '2026-04-01 05:00:00', '2026-04-01 06:00:00'), 'Other text', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-04-01', 0);
