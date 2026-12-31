-- The page that makes invoices.
-- signs in
-- /en/invoice/
-- /en/invoice/?daterange=2026-03-01+-+2026-04-30&template=931
-- /en/invoice/?daterange=2026-03-01+-+2026-04-30&template=932&performSearch=performSearch
-- /en/invoice/?daterange=&template=933
-- /en/invoice/?daterange=&template=934
-- /en/invoice/?daterange=&template=935
-- /en/invoice/?daterange=&template=936
-- /en/invoice/?daterange=&template=937
-- /en/invoice/?daterange=&template=938
-- /en/invoice/?daterange=&template=939
-- /en/invoice/?daterange=
-- /en/invoice/?daterange=&template=99
-- /en/invoice/?daterange=&template=931&exported=1
-- /en/invoice/?daterange=&template=931&exported=5
-- /en/invoice/?daterange=&template=931&customers[]=1
-- /en/invoice/?daterange=&template=931&customers[]=1&customers[]=2&projects[]=1
-- /en/invoice/?daterange=&template=931&activities[]=2&tags[]=1
-- /en/invoice/?daterange=&template=931&users[]=2
-- /en/invoice/?daterange=&template=931&teams[]=1
-- /en/invoice/?daterange=&template=931&searchTerm=long
-- /en/invoice/?daterange=&template=931&searchTerm=nothing-like-this
-- /en/invoice/?daterange=&template=931&invoiceDate=5/6/2026
-- /en/invoice/?daterange=x&template=931
-- /en/invoice/?daterange=&template=931&customers[]=99
-- /en/invoice/preview/1/x
-- /de/invoice/?daterange=&template=931
-- /ar/invoice/?daterange=2026-03-01+-+2026-03-31&template=931
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id) VALUES
  (931, 'Default', 'Invoice', 30, 19, 'default', 'default', 'default', 'en', 1),
  (932, 'Short <b>', 'Rechnung', 14, 7.7, 'short', 'date', 'invoice', 'de', 2),
  (933, 'User', 'Invoice', 14, 0, 'user', 'default', 'invoice', 'en', NULL),
  (934, 'Project', 'Invoice', 14, 19, 'project', 'default', 'invoice', 'en', NULL),
  (935, 'Activity', 'Invoice', 14, 19, 'activity', 'default', 'invoice', 'en', NULL),
  (936, 'Date', 'Invoice', 14, 19, 'date', 'default', 'invoice', 'en', NULL),
  (937, 'Week', 'Invoice', 14, 19, 'weekly', 'default', 'invoice', 'en', NULL),
  (938, 'No calculator', 'Invoice', 14, 19, 'missing', 'default', 'invoice', 'en', NULL),
  (939, 'No number', 'Invoice', 14, 19, 'default', 'missing', 'invoice', 'en', NULL);
UPDATE kimai2_customers SET invoice_template_id = 932 WHERE id = 2;
UPDATE kimai2_timesheet SET fixed_rate = 12.345 WHERE id = 107;
UPDATE kimai2_timesheet SET description = '# Title\n**bold** text' WHERE id = 108;
-- See `export.sql` for the name of the team.
INSERT INTO kimai2_teams (id, name) VALUES (1, '');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT id, 1, username = 'lead' FROM kimai2_users WHERE username IN ('worker', 'lead');
