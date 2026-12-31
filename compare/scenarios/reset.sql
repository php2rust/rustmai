-- Brings the test database back to `timesheets.sql`, with 140 more records.
-- /en/timesheet/
-- /en/timesheet/page/3
-- /en/timesheet/page/9
-- /en/timesheet/page/5?size=10
-- /en/timesheet/?orderBy=rate&size=500
-- /en/timesheet/?exported=4&size=20
-- /en/timesheet/?tags[]=1&tags[]=2&size=500
-- /en/timesheet/?projects[]=999
-- /en/timesheet/?orderBy=nope&order=nope
-- /en/timesheet/?searchTerm[]=a&unknown=1
-- /en/admin/customer/
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
DELETE FROM kimai2_bookmarks;
DELETE FROM kimai2_configuration;
DELETE FROM kimai2_roles_permissions;
DELETE FROM kimai2_roles WHERE name NOT IN ('ROLE_USER', 'ROLE_TEAMLEAD', 'ROLE_ADMIN', 'ROLE_SUPER_ADMIN');
UPDATE kimai2_users SET roles = ELT(FIELD(username, 'worker', 'lead'), '[]', '["ROLE_TEAMLEAD"]') WHERE username IN ('worker', 'lead');
DELETE FROM kimai2_teams;
DELETE FROM kimai2_users WHERE id > 4;
DELETE FROM kimai2_user_preferences WHERE user_id IN (@worker, @lead)
  AND name IN ('locale', 'timezone', 'first_weekday', 'daily_stats', 'calendar_initial_view');
DELETE FROM kimai2_user_preferences WHERE user_id IN (@worker, @lead)
  AND name IN ('hourly_rate', 'internal_rate');
DELETE FROM kimai2_user_preferences WHERE name IN ('_latest_approval', '__pw_reset__', '__internal', 'own_field', 'export_decimal');
-- All users have seen the first steps, or each page is only a redirect.
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT id, '__wizards__', 'intro,profile' FROM kimai2_users WHERE id > 1
ON DUPLICATE KEY UPDATE value = 'intro,profile';
DELETE FROM kimai2_working_times;
DELETE FROM kimai2_customers_comments;
DELETE FROM kimai2_projects_comments;
DELETE FROM kimai2_customers_rates;
DELETE FROM kimai2_projects_rates;
DELETE FROM kimai2_activities_rates;
DELETE FROM kimai2_export_templates;
UPDATE kimai2_users SET alias = NULL, account = NULL, color = NULL, supervisor_id = NULL;
DELETE FROM kimai2_customers WHERE id > 3;
DELETE FROM kimai2_customers_meta;
DELETE FROM kimai2_projects_meta;
DELETE FROM kimai2_activities_meta;
DELETE FROM kimai2_timesheet_meta;
DELETE FROM kimai2_projects_meta;
DELETE FROM kimai2_activities_meta;
DELETE FROM kimai2_invoices;
DELETE FROM kimai2_invoice_templates;
UPDATE kimai2_customers SET name = ELT(id, 'Ångström & Söhne', 'Tokyo <Trading>', 'Hidden Ltd');
UPDATE kimai2_projects SET name = ELT(id, 'Website', '東京 Office', 'Old project') WHERE id < 4;
UPDATE kimai2_activities SET name = ELT(id, 'Programming', 'Design', 'Meeting'), project_id = ELT(id, NULL, 1, 2) WHERE id < 4;
UPDATE kimai2_customers SET number = NULL, vat_id = NULL, company = NULL, comment = NULL, contact = NULL, address_line1 = NULL,
  postcode = NULL, city = NULL, phone = NULL, fax = NULL, mobile = NULL, email = NULL, homepage = NULL, invoice_email = NULL,
  visible = id < 3, billable = id < 3, address = NULL, address_line2 = NULL, address_line3 = NULL, invoice_template_id = NULL, invoice_text = NULL, buyer_reference = NULL,
  color = IF(id = 1, '#009688', NULL),
  budget = 0, time_budget = 0, budget_type = NULL, language = ELT(id, 'de', 'ja', 'en');
UPDATE kimai2_projects SET number = NULL, order_number = NULL, locked_until = NULL, start = NULL, end = NULL, timezone = NULL,
  comment = NULL, order_date = NULL, invoice_text = NULL, visible = id < 3, billable = id < 3, global_activities = id <> 2,
  color = IF(id = 1, '#FF5722', NULL),
  budget = 0, time_budget = 0, budget_type = NULL;
UPDATE kimai2_activities SET number = NULL, comment = NULL, invoice_text = NULL, color = IF(id = 1, '#2196F3', NULL), visible = 1, billable = id < 3,
  budget = 0, time_budget = 0, budget_type = NULL;
DELETE FROM kimai2_timesheet WHERE id > 100;
UPDATE kimai2_timesheet SET exported = (id = 2);
DELETE FROM kimai2_activities WHERE id > 3;
DELETE FROM kimai2_projects WHERE id > 3;
DELETE FROM kimai2_tags WHERE id > 2;
UPDATE kimai2_tags SET name = ELT(id, 'urgent', 'remote'), visible = 1, color = ELT(id, NULL, '#00a65a');
INSERT INTO kimai2_timesheet (id, `user`, activity_id, project_id, start_time, end_time, duration, description, rate, hourly_rate, exported, timezone, internal_rate, billable, category, date_tz, `break`)
SELECT 100 + seq, IF(seq % 7 = 0, @lead, @worker), 1 + seq % 3, 1 + (seq * 5) % 3,
  '2026-03-20 00:10:00' + INTERVAL seq * 11 HOUR,
  IF(seq = 90, NULL, '2026-03-20 00:10:00' + INTERVAL seq * 11 HOUR + INTERVAL (seq * 37) % 900 MINUTE),
  IF(seq = 90, NULL, ((seq * 37) % 900) * 60),
  ELT(1 + seq % 5, NULL, '', 'Line one\r\nLine *two* https://example.com/a?b=1&c=2', '<script>alert(1)</script>', REPEAT('long text ', 30)),
  seq * 3.335, seq * 0.77, seq % 4 = 0,
  ELT(1 + seq % 4, 'UTC', 'America/New_York', 'Asia/Tokyo', 'Europe/Berlin'),
  seq * 2.005, seq % 3 <> 0, 'work', DATE('2026-03-20 00:10:00' + INTERVAL seq * 11 HOUR), (seq % 6) * 300
FROM seq_1_to_140;
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) SELECT 100 + seq, 1 + seq % 2 FROM seq_1_to_140 WHERE seq % 3 = 0;
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) SELECT 100 + seq, 2 - seq % 2 FROM seq_1_to_140 WHERE seq % 9 = 0;
DELETE FROM kimai2_access_token WHERE name = 'compare';
UPDATE kimai2_user_preferences SET value = 'en' WHERE name = 'language';
