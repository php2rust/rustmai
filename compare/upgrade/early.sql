-- Rows for a database before `Version20200205115244`: each migration that changes rows has some.
INSERT INTO kimai2_users (id, username, username_canonical, email, email_canonical, password, alias, enabled, registration_date, roles, api_token, auth) VALUES
  (1, 'one', 'one', 'one@example.test', 'one@example.test', 'x', 'First', 1, '2019-01-02 03:04:05', 'a:1:{i:0;s:16:"ROLE_SUPER_ADMIN";}', 'token', 'kimai'),
  (2, 'two', 'two', 'two@example.test', 'two@example.test', 'x', NULL, 1, NULL, 'a:0:{}', NULL, NULL),
  (3, 'three', 'three', 'three@example.test', 'three@example.test', 'x', NULL, 0, NULL, 'a:3:{i:0;s:13:"ROLE_TEAMLEAD";i:2;s:6:"ROLE_Ä";i:5;s:13:"ROLE_TEAMLEAD";}', NULL, 'ldap'),
  (4, 'four', 'four', 'four@example.test', 'four@example.test', 'x', NULL, 1, NULL, 'broken', NULL, 'saml'),
  (5, 'five', 'five', 'five@example.test', 'five@example.test', 'x', NULL, 1, NULL, '["ROLE_ADMIN","ROLE_/"]', NULL, 'kimai'),
  (6, 'six', 'six', 'six@example.test', 'six@example.test', 'x', NULL, 1, NULL, 'a:1:{i:0;i:5;}', NULL, 'kimai'),
  (7, 'seven', 'seven', 'seven@example.test', 'seven@example.test', 'x', NULL, 1, NULL, 'O:8:"stdClass":0:{}', NULL, 'kimai');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (1, 'language', 'de'), (1, 'timezone', 'Europe/Berlin'), (1, 'work_monday', '28800'), (1, 'work_tuesday', '0'),
  (2, 'language', 'de_AT'), (2, 'work_sunday', '3600'), (2, 'work_contract_type', 'week'), (2, 'theme.layout', 'boxed'),
  (3, 'language', 'xx'), (3, 'work_friday', '0'), (3, 'hourly_rate', '55.5'), (4, 'language', 'zh_Hant_TW'),
  (5, 'language', NULL), (5, 'work_friday', '7200'), (5, 'work_monday', '7200'), (6, 'language', 'pt_AO'), (7, 'language', 'fr-FR');
INSERT INTO kimai2_configuration (name, value) VALUES
  ('defaults.user.language', 'ja'), ('defaults.customer.language', 'fr'), ('timesheet.rules.allow_future_times', '0');
INSERT INTO kimai2_roles (id, name) VALUES (1, 'ROLE_CUSTOM');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES (1, 'view_user', 1), (1, 'view_all_data', 0);
INSERT INTO kimai2_teams (id, teamlead_id, name) VALUES (1, 1, 'A'), (2, 3, 'B'), (3, 2, 'No member');
INSERT INTO kimai2_users_teams (user_id, team_id) VALUES (1, 1), (2, 1), (3, 2), (1, 2), (4, 3);
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, fixed_rate, hourly_rate, email, vat_id) VALUES
  (1, 'Hourly', 1, 'DE', 'EUR', 'Europe/Berlin', NULL, 100.25, 'a@example.test', 'DE1'),
  (2, 'Fixed', 0, 'JP', 'JPY', 'Asia/Tokyo', 5000, 10, NULL, NULL), (3, 'None', 1, 'US', 'USD', 'UTC', NULL, NULL, NULL, NULL);
INSERT INTO kimai2_projects (id, customer_id, name, visible, fixed_rate, hourly_rate, order_date, start, end, timezone, order_number) VALUES
  (1, 1, 'Zero', 1, 0, 1, '2020-01-01 10:00:00', '2020-01-01 10:00:00', NULL, 'Europe/Berlin', 'O-1'),
  (2, 2, 'None', 1, NULL, NULL, NULL, NULL, '2021-01-01 00:00:00', NULL, NULL);
INSERT INTO kimai2_activities (id, project_id, name, visible, fixed_rate, hourly_rate) VALUES (1, NULL, 'Global', 1, NULL, 0.1), (2, 1, 'Own', 0, 12.345678, NULL);
INSERT INTO kimai2_tags (id, name) VALUES (1, 'tag'), (2, 'Other');
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, fixed_rate, hourly_rate, exported, timezone) VALUES
  (1, 1, 1, 1, '2019-12-31 23:30:00', '2020-01-01 00:30:00', 3600, 'text', 10, NULL, 10, 1, 'Europe/Berlin'),
  (2, 2, 2, 1, '2019-12-31 14:59:59', NULL, NULL, NULL, 0, 5, NULL, 0, 'Asia/Tokyo'),
  (3, 2, 2, 1, '2019-12-31 15:00:00', '2019-12-31 16:00:00', 3600, 'b', 1, NULL, 1, 0, 'Asia/Tokyo'),
  (4, 3, 1, 2, '2020-03-08 07:30:00', '2020-03-08 08:00:00', 1800, NULL, 1, NULL, 1, 0, 'America/New_York');
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) VALUES (1, 1), (1, 2), (3, 1);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES (1, 'own', 'x', 1);
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'own', 'x', 1);
INSERT INTO kimai2_customers_comments (customer_id, created_by_id, message, created_at, pinned) VALUES (1, 1, 'text', '2020-01-01 10:00:00', 1);
INSERT INTO kimai2_invoice_templates (id, name, title, company, due_days, vat, calculator, number_generator, renderer, language, decimal_duration) VALUES
  (1, 'A', 'A', 'Company', 14, 19, 'default', 'default', 'default', 'de', 1), (2, 'B', 'B', 'Company', 14, NULL, 'short', 'date', 'invoice', NULL, 0);
