-- The list of the projects, with all their fields and 60 more of them.
-- /en/admin/project/
-- /en/admin/project/page/2
-- /en/admin/project/page/9
-- /en/admin/project/?visibility=2
-- /en/admin/project/?visibility=3&size=100
-- /en/admin/project/?visibility=7
-- /en/admin/project/?customers[]=1
-- /en/admin/project/?customers[]=1&customers[]=2&size=100
-- /en/admin/project/?customers[]=99
-- /en/admin/project/?customers=1
-- /en/admin/project/?customers[]=3&visibility=3
-- /en/admin/project/?searchTerm=note
-- /en/admin/project/?searchTerm=O1+!mobile
-- /en/admin/project/?searchTerm=color:red
-- /en/admin/project/?searchTerm=x
-- /en/admin/project/?orderBy=customer&order=DESC&size=100
-- /en/admin/project/?orderBy=number&order=DESC&size=100
-- /en/admin/project/?orderBy=orderNumber&order=DESC&size=100
-- /en/admin/project/?orderBy=orderDate&order=DESC&size=100
-- /en/admin/project/?orderBy=project_start&order=DESC&size=100
-- /en/admin/project/?orderBy=project_end&order=DESC&size=100
-- /en/admin/project/?orderBy=lockedUntil&order=DESC&size=100
-- /en/admin/project/?orderBy=budget&order=DESC&size=100
-- /en/admin/project/?orderBy=comment&order=DESC&size=100
-- /en/admin/project/?orderBy=visible&order=DESC&size=100
-- /en/admin/project/?orderBy=start&order=DESC&size=100
-- /de/admin/project/?visibility=3
-- /ja/admin/project/?visibility=3
-- /ar/admin/project/
UPDATE kimai2_projects SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', order_number = 'PO "1"', order_date = '2026-03-01 23:00:00',
  start = '2026-03-04 23:00:00', end = '2026-12-31 22:59:59', locked_until = '2026-03-15', timezone = 'Europe/Berlin', budget = 12345.678,
  time_budget = 360000 WHERE id = 1;
UPDATE kimai2_projects SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90 WHERE id = 2;
INSERT INTO kimai2_projects (id, customer_id, name, number, comment, visible, order_number, order_date, start, end, locked_until,
  timezone, color, time_budget, budget, budget_type, billable, global_activities, created_at)
SELECT 100 + seq, 1 + seq % 3, CONCAT(ELT(1 + seq % 3, 'Project ', 'Änderung ', 'project '), LPAD(seq, 3, '0')), LPAD(seq * 7 % 60, 4, '0'),
  ELT(1 + seq % 4, NULL, 'A note', 'A mobile <b>note</b>', ''), seq % 9 <> 0, IF(seq % 2, CONCAT('O', seq * 11 % 60), NULL),
  IF(seq % 5, '2026-01-10 23:00:00' + INTERVAL seq * 13 % 60 DAY, NULL), IF(seq % 3 = 1, '2026-01-31 23:00:00' + INTERVAL seq * 17 % 60 DAY, NULL),
  IF(seq % 3 < 2, '2026-02-27 22:59:59' + INTERVAL seq * 19 % 60 DAY, NULL), IF(seq % 7 = 0, '2026-02-01' + INTERVAL seq DAY, NULL),
  ELT(1 + seq % 4, 'Europe/Berlin', 'UTC', 'America/New_York', NULL), IF(seq % 5 = 0, '#d2d6de', NULL), (seq % 3) * 5400, (seq % 4) * 99.5,
  IF(seq % 4 = 1, 'month', NULL), seq % 2, 1, '2026-01-05 08:00:00'
FROM seq_1_to_60;
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (105, 'color', 'blue', 1);
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'columns', 'project_admin',
  '{"customer":true,"comment":true,"number":true,"orderNumber":true,"orderDate":true,"project_start":true,"project_end":true,"lockedUntil":true,"budget":true,"timeBudget":true,"billable":true,"visible":true}'
FROM kimai2_users WHERE username = 'boss';
