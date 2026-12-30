-- Templates that an administrator stored, and records with all values.
-- /en/timesheet/export/901
-- /de/timesheet/export/901
-- /en/timesheet/export/902
-- /en/timesheet/export/903
-- /ja/timesheet/export/904
-- /en/timesheet/export/905
-- /en/timesheet/export/906
-- /en/timesheet/export/907
-- /en/timesheet/export/909
-- /en/timesheet/export/910
-- /en/timesheet/export/0901
-- /en/timesheet/export/csv?customers[]=1
-- /en/timesheet/export/xlsx?customers[]=1&projects[]=1
-- /en/timesheet/export/csv?projects[]=2
-- /en/timesheet/export/csv?projects[]=3
-- /en/timesheet/export/print?customers[]=3
-- /en/timesheet/
DELETE FROM kimai2_export_templates;
SET @all = '["id","date","begin","end","duration","duration_seconds","duration_decimal","break","break_seconds","break_decimal","currency","rate","internal_rate","hourly_rate","fixed_rate","user.alias","user.name","user.email","user.account_number","customer.name","project.name","activity.name","description","exported","billable","tags","type","category","customer.number","project.number","activity.number","customer.vat_id","project.order_number","date","nothing","user.meta.x"]';
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'All, semicolon', 'csv', NULL, @all, '{"user_access":true,"separator":";"}'),
  (902, 'All, German', 'csv', 'de', @all, '{"user_access":true,"separator":","}'),
  (903, 'All, Arabic <b>', 'xlsx', 'ar', @all, '{"user_access":true}'),
  (904, 'Some', 'xlsx', NULL, '["duration_decimal","rate","break","description"]', '{"user_access":true}'),
  (905, 'Not for all', 'csv', 'en', @all, '{"user_access":false}'),
  (906, 'No column', 'csv', 'en', '["nothing"]', '{"user_access":true}'),
  (907, 'Only rates', 'xlsx', 'en', '["rate","internal_rate"]', '{"user_access":true}'),
  (909, 'Unknown', 'ods', 'en', @all, '{"user_access":true}'),
  (910, 'Text as permission', 'csv', 'en', @all, '{"user_access":"1"}');
UPDATE kimai2_users SET alias = 'Wörker "One"', account = 'A-1' WHERE username = 'worker';
UPDATE kimai2_users SET alias = '0', account = '' WHERE username = 'lead';
UPDATE kimai2_customers SET number = '0042', vat_id = 'DE 123', company = ' Größe & "Söhne"/GmbH? 100% ' WHERE id = 1;
UPDATE kimai2_customers SET company = '0' WHERE id = 2;
UPDATE kimai2_projects SET number = '1e3', order_number = '=1+1' WHERE id = 1;
UPDATE kimai2_activities SET number = 'x;y' WHERE id = 1;
UPDATE kimai2_timesheet SET description = '=1+1' WHERE id = 101;
UPDATE kimai2_timesheet SET description = CONCAT('Add', 'dde', ' "x"; y') WHERE id = 102;
UPDATE kimai2_timesheet SET description = '\tTab' WHERE id = 103;
UPDATE kimai2_timesheet SET description = CONCAT('-', REPEAT('ä', 32766)) WHERE id = 104;
UPDATE kimai2_timesheet SET description = '🙂 back\\"slash' WHERE id = 105;
UPDATE kimai2_timesheet SET duration = -3725, rate = -0.001 WHERE id = 106;
UPDATE kimai2_timesheet SET duration = 1000000, rate = 1234567.891, internal_rate = 0.005, fixed_rate = 12.345 WHERE id = 107;
UPDATE kimai2_timesheet SET fixed_rate = 1.005, hourly_rate = NULL, internal_rate = NULL WHERE id = 108;
UPDATE kimai2_timesheet SET duration = 59, `break` = 59 WHERE id = 109;
