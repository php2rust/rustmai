-- The files of the export page.
-- POST /en/export/data?renderer=csv&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=xlsx&daterange=2026-03-01+-+2026-04-30&state=3&exported=5
-- POST /en/export/data?renderer=pdf&daterange=2026-03-01+-+2026-05-31&state=3&exported=1
-- POST /en/export/data?renderer=print&daterange=2026-03-01+-+2026-04-30&state=3&exported=1
-- POST /de/export/data?renderer=print&daterange=&state=1&exported=1&customers[]=1
-- POST /en/export/data?renderer=pdf&daterange=2026-03-01+-+2026-04-30&state=3&exported=5&markAsExported=1
-- POST /en/export/data?renderer=print&daterange=2026-03-01+-+2026-04-30&state=3&exported=5&markAsExported=1&users[]=2
-- POST /en/export/data?renderer=csv&daterange=2026-03-01+-+2026-04-30&state=3&exported=5&markAsExported=0&projects[]=2
-- POST /en/export/data?renderer=922&daterange=&state=3&exported=5&markAsExported=1&customers[]=2
-- POST /en/export/data?renderer=923&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=924&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=nothing&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=&daterange=&state=3&exported=1
-- POST /en/export/data?renderer=csv&daterange=x&state=3&exported=1
-- POST /en/export/data?renderer=csv&daterange=&state=3&exported=1&unknown=1
-- POST /en/export/data?renderer=csv&daterange=&state=3&exported=1&_token=x
-- POST /en/export/data?renderer=timesheet.pdf.twig&daterange=2026-03-01+-+2026-04-30&state=3&exported=1
-- POST /en/export/data?renderer=print&daterange=2026-03-01+-+2026-04-30&state=3&exported=1&projects[]=1&activities[]=1&tags[]=urgent&billable=1
-- /en/export/data
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (922, 'A CSV file', 'csv', 'de', '["date","customer.name","rate"]', '{"separator":";"}'),
  (923, 'A table', 'pdf', 'de', '["date","customer.name","rate"]', '{"summary_columns":"rate"}'),
  (924, 'Unknown', 'docx', 'ja', '["date"]', '{"user_access":true}');
UPDATE kimai2_projects SET time_budget = 360000, budget = 5000 WHERE id = 1;
UPDATE kimai2_projects SET time_budget = 36000, budget = 100, budget_type = 'month' WHERE id = 2;
UPDATE kimai2_activities SET time_budget = 36000, budget = 100 WHERE id = 2;
UPDATE kimai2_activities SET time_budget = 72000, budget = 200, budget_type = 'month' WHERE id = 3;
UPDATE kimai2_timesheet SET exported = 1 WHERE id BETWEEN 120 AND 130;
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'export_decimal', '1' FROM kimai2_users WHERE username = 'lead';
