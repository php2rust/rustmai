-- The report and the settings.
-- /en/reporting/
-- /es/reporting/
-- /en/reporting/support-hours
-- /en/reporting/support-hours?month=2026-08
-- /es/reporting/support-hours?month=2026-08
-- /ar/reporting/support-hours?month=2026-08&customers[]=901&customers[]=903&customers[]=901
-- /en/reporting/support-hours?month=2026-08&customers=901
-- /en/reporting/support-hours?month=2026-08&customers[]=x&customers[]=-1&customers[a][]=1
-- /en/reporting/support-hours?month=2026-08&customers[]=77
-- /en/reporting/support-hours?month=2026-8
-- /en/reporting/support-hours?month=2026-13
-- /en/reporting/support-hours?month[]=2026-08
-- /en/reporting/support-hours?month=2026-01
-- /en/reporting/support-hours?month=2026-04
-- /de/reporting/support-hours?month=2026-04&page=2
-- /en/reporting/support-hours?from=2026-01-01&to=2026-12-31&page=2&customers[]=1&customers[]=901
-- /en/reporting/support-hours?from=2026-01-01&to=2026-12-31&page=99
-- /en/reporting/support-hours?from=2026-01-01&to=2026-12-31&page=x
-- /en/reporting/support-hours?from=2026-01-01&to=2026-12-31&page=-3
-- /en/reporting/support-hours?from=2026-08-01&to=2026-08-31
-- /de/reporting/support-hours?from=2026-08-01&to=2026-08-02
-- /en/reporting/support-hours?from=2026-08-31&to=2026-08-01
-- /en/reporting/support-hours?from=2026-02-31&to=2026-08-01&month=2026-08
-- /en/reporting/support-hours?from=2026-08-01
-- /en/reporting/support-hours/settings
-- /es/reporting/support-hours/settings
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (901, 'zoe', 'zoe@example.test', 'x', ' Zoë <b> ', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (902, 'gone', 'gone@example.test', 'x', 'Gone', 0, NULL, '[]', 'kimai', 0);
INSERT INTO kimai2_customers (id, name, visible, billable, country, currency, timezone) VALUES
  (901, 'A/B: a very long name [of a customer]', 1, 1, 'DE', 'EUR', 'Europe/Berlin'),
  (902, 'a-b- a very long name -of a customer-', 1, 1, 'DE', 'EUR', 'Europe/Berlin'),
  (903, '\'Summary\'', 1, 1, 'DE', 'EUR', 'Europe/Berlin'),
  (904, 'Resumen', 0, 1, 'DE', 'EUR', 'Europe/Berlin');
INSERT INTO kimai2_projects (id, customer_id, name, visible, billable, budget, time_budget, color, global_activities) VALUES
  (901, 901, 'Support', 1, 1, 0, 0, NULL, 1), (902, 902, 'SUPPORT', 1, 1, 0, 0, NULL, 1),
  (903, 903, 'Help <b>', 0, 1, 0, 0, NULL, 1), (904, 904, 'Other', 1, 1, 0, 0, NULL, 1);
INSERT INTO kimai2_timesheet (id, `user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz, description) VALUES
  (901, 2, 1, 901, '2026-07-31 22:30:00', '2026-07-31 23:30:00', 3600, 0, 1, 'Europe/Berlin', '2026-08-01', ' First\nsecond line '),
  (902, 901, 1, 901, '2026-08-02 08:00:00', '2026-08-02 09:30:30', 5430, 0, 1, 'UTC', '2026-08-02', NULL),
  (903, 902, 1, 901, '2026-08-02 08:00:00', '2026-08-02 09:30:30', 5430, 0, 1, 'UTC', '2026-08-02', 'not enabled'),
  (904, 2, 1, 902, '2026-08-03 08:00:00', '2026-08-03 08:00:00', 0, 0, 1, 'UTC', '2026-08-03', 'no time'),
  (905, 3, 1, 903, '2026-08-04 08:00:00', '2026-08-08 12:01:00', 360060, 0, 0, 'UTC', '2026-08-04', '<b>long</b> 世界'),
  (906, 901, 1, 904, '2026-08-31 08:00:00', '2026-08-31 08:20:00', 1200, 0, 1, 'UTC', '2026-08-31', 'x'),
  (907, 901, 1, 901, '2026-08-31 09:00:00', NULL, 0, 0, 1, 'UTC', '2026-08-31', 'open');
INSERT INTO kimai2_configuration (name, value) VALUES ('support_hours.recipients', 'a@example.test,wrong,b@example.test'),
  ('support_hours.project_names', 'support,Help <b>'), ('support_hours.project_ids', '904,x,99'), ('support_hours.customer_ids', '1');
