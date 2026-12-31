-- PDF files: the one that is always there, and stored templates.
-- /en/timesheet/export/pdf
-- /de/timesheet/export/pdf
-- /ja/timesheet/export/pdf
-- /ar/timesheet/export/pdf
-- /en/timesheet/export/pdf?daterange=3/1/2026+-+3/31/2026
-- /en/timesheet/export/pdf?customers[]=1&projects[]=1
-- /en/team/timesheet/export/pdf
-- /de/team/timesheet/export/pdf?daterange=01.03.2026+-+31.03.2026
-- /en/timesheet/export/921
-- /en/team/timesheet/export/921
-- /en/timesheet/export/922
-- /ja/team/timesheet/export/922
-- /en/team/timesheet/export/923
-- /en/team/timesheet/export/924
-- /en/timesheet/export/925
DELETE FROM kimai2_export_templates;
SET @all = '["id","date","begin","end","duration","break","currency","rate","internal_rate","hourly_rate","fixed_rate","user.alias","customer.name","project.name","activity.name","description","exported","billable","tags","type","category"]';
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (921, 'Table <b>', 'pdf', NULL, '["date","begin","end","user.name","project.name","duration","rate"]', '{"user_access":true,"name":"My title & more"}'),
  (922, 'Sums, German', 'pdf', 'de', '["date","description","duration_decimal","internal_rate","billable","tags"]', '{"user_access":true,"summary_columns":"project_budget_time,project_budget_money,duration,duration_decimal,internal_rate,rate","pageSize":"Letter","font":"dejavuserif"}'),
  (923, 'All', 'pdf', 'en', @all, '{"user_access":true,"orientation":"landscape","pageSize":"A4","summary_columns":"rate"}'),
  (924, 'Seconds', 'pdf', 'ja', '["date","duration_seconds","break_decimal","hourly_rate","fixed_rate","exported","customer.number","user.email"]', '{"user_access":true,"summary_columns":"duration","pageSize":"B7"}'),
  (925, 'No column', 'pdf', 'en', '["nothing"]', '{"user_access":true}');
UPDATE kimai2_projects SET time_budget = 360000, budget = 5000 WHERE id = 1;
UPDATE kimai2_projects SET time_budget = 36000, budget = 100, budget_type = 'month' WHERE id = 2;
UPDATE kimai2_users SET alias = 'Wörker "One"' WHERE username = 'worker';
UPDATE kimai2_timesheet SET fixed_rate = 12.345, `break` = 600 WHERE id = 107;
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'export_decimal', '1' FROM kimai2_users WHERE username = 'lead' ON DUPLICATE KEY UPDATE value = '1';
