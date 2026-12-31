-- The page for the export of time records.
-- /en/export/
-- /en/export/?performSearch=performSearch
-- /en/export/?daterange=2026-03-01+-+2026-04-30
-- /en/export/?daterange=2026-03-01+-+2026-04-30&performSearch=performSearch
-- /en/export/?daterange=&performSearch=performSearch
-- /en/export/?daterange=&state=1&exported=1&performSearch=performSearch
-- /en/export/?daterange=&state=2&exported=5&performSearch=performSearch
-- /en/export/?daterange=&exported=4&performSearch=performSearch
-- /en/export/?daterange=&customers[]=1&performSearch=performSearch
-- /en/export/?daterange=&projects[]=3&customers[]=3&performSearch=performSearch
-- /en/export/?daterange=&activities[]=2&tags[]=1&performSearch=performSearch
-- /en/export/?daterange=&users[]=2&performSearch=performSearch
-- /en/export/?daterange=&users[]=3&users[]=1&performSearch=performSearch
-- /en/export/?daterange=&projects[]=3&performSearch=performSearch
-- /en/export/?daterange=&billable=0&performSearch=performSearch
-- /en/export/?daterange=&searchTerm=long&performSearch=performSearch
-- /en/export/?daterange=x&performSearch=performSearch
-- /en/export/?daterange=&state=9&exported=9&performSearch=performSearch
-- /en/export/?daterange=&markAsExported=1&renderer=csv&performSearch=performSearch
-- /en/export/?daterange=&customers[]=99&performSearch=performSearch
-- /en/export/?daterange=&orderBy=rate&size=5&performSearch=performSearch
-- /de/export/?daterange=&performSearch=performSearch
-- /ar/export/?daterange=2026-03-01+-+2026-03-31&performSearch=performSearch
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (921, 'Table <b>', 'pdf', NULL, '["date"]', '{"user_access":true}'),
  (922, 'A CSV file', 'csv', 'de', '["date"]', '{}'),
  (923, 'csv', 'csv', 'en', '["date"]', '{"user_access":false}'),
  (924, 'Unknown', 'docx', 'ja', '["date"]', '{"user_access":true}');
-- Kimai reads the records with teams that have no name in the memory: with
-- records, the choice of the teams is empty. That is an error of Kimai, so the
-- team here has an empty name.
INSERT INTO kimai2_teams (id, name) VALUES (1, '');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) SELECT id, 1, username = 'lead' FROM kimai2_users WHERE username IN ('worker', 'lead');
UPDATE kimai2_timesheet SET fixed_rate = 12.345 WHERE id = 107;
UPDATE kimai2_timesheet SET exported = 1 WHERE id BETWEEN 120 AND 130;
