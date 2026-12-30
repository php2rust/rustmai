-- The list of the activities, with all their fields and 60 more of them.
-- /en/admin/activity/
-- /en/admin/activity/page/2
-- /en/admin/activity/page/9
-- /en/admin/activity/?visibility=2
-- /en/admin/activity/?visibility=3&size=100
-- /en/admin/activity/?visibility=7
-- /en/admin/activity/?customers[]=1
-- /en/admin/activity/?customers[]=1&customers[]=2&size=100
-- /en/admin/activity/?customers[]=99
-- /en/admin/activity/?customers[]=3&visibility=3
-- /en/admin/activity/?customers=1
-- /en/admin/activity/?projects[]=1
-- /en/admin/activity/?projects[]=2
-- /en/admin/activity/?projects[]=1&projects[]=2&size=100
-- /en/admin/activity/?projects[]=3&visibility=3
-- /en/admin/activity/?projects[]=99
-- /en/admin/activity/?projects=1
-- /en/admin/activity/?projects[]=1&customers[]=2
-- /en/admin/activity/?globalsOnly=1
-- /en/admin/activity/?globalsOnly=1&visibility=2
-- /en/admin/activity/?globalsOnly=1&projects[]=1
-- /en/admin/activity/?globalsOnly=0
-- /en/admin/activity/?globalsOnly=2
-- /en/admin/activity/?globalsOnly=1&searchTerm=note
-- /en/admin/activity/?searchTerm=note
-- /en/admin/activity/?searchTerm=0007+!mobile
-- /en/admin/activity/?searchTerm=color:red
-- /en/admin/activity/?searchTerm=x
-- /en/admin/activity/?orderBy=customer&order=DESC&size=100
-- /en/admin/activity/?orderBy=project&order=DESC&size=100
-- /en/admin/activity/?orderBy=number&order=DESC&size=100
-- /en/admin/activity/?orderBy=budget&order=DESC&size=100
-- /en/admin/activity/?orderBy=timeBudget&size=100
-- /en/admin/activity/?orderBy=comment&order=DESC&size=100
-- /en/admin/activity/?orderBy=visible&order=DESC&size=100
-- /en/admin/activity/?orderBy=id&order=DESC&size=100
-- /de/admin/activity/?visibility=3
-- /ja/admin/activity/?visibility=3
-- /ar/admin/activity/
UPDATE kimai2_activities SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', budget = 12345.678, time_budget = 360000, color = '#ff8800' WHERE id = 1;
UPDATE kimai2_activities SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90, invoice_text = 'Text' WHERE id = 2;
UPDATE kimai2_activities SET budget = 1234.5, number = '=1+1', billable = 0 WHERE id = 3;
INSERT INTO kimai2_activities (id, project_id, name, number, comment, visible, color, time_budget, budget, budget_type, billable, created_at)
SELECT 100 + seq, IF(seq % 4, seq % 4, NULL), CONCAT(ELT(1 + seq % 3, 'Activity ', 'Änderung ', 'activity '), LPAD(seq, 3, '0')), LPAD(seq * 7 % 60, 4, '0'),
  ELT(1 + seq % 4, NULL, 'A note', 'A mobile <b>note</b>', ''), seq % 9 <> 0, IF(seq % 5 = 0, '#d2d6de', NULL), (seq % 3) * 5400, (seq % 5) * 99.5,
  IF(seq % 5 = 1, 'month', NULL), seq % 2, '2026-01-05 08:00:00'
FROM seq_1_to_60;
INSERT INTO kimai2_configuration (name, value) VALUES ('defaults.customer.currency', 'CHF');
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (105, 'color', 'blue', 1);
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'columns', 'activity_admin',
  '{"project":true,"comment":true,"number":true,"budget":true,"timeBudget":true,"billable":true,"visible":true}'
FROM kimai2_users WHERE username = 'boss';
