-- All projects of a search, with all values, also dates of other time zones.
-- /en/admin/project/export
-- /de/admin/project/export
-- /ja/admin/project/export
-- /en/admin/project/export?orderBy=number&order=DESC
-- /en/admin/project/export?visibility=3&customers[]=1
-- /en/admin/project/export?visibility=2
-- /en/admin/project/export?searchTerm=nothing-has-this
-- /en/admin/project/export?searchTerm=Website&size=10&page=3
-- /en/admin/project/export?visibility=nonsense&orderBy=nonsense&unknown=1
-- /en/admin/project/export?visibility=3&orderBy=project_start
UPDATE kimai2_projects SET number = '0012', comment = 'first line\r\nthe second line is longer', order_number = '1.50',
  order_date = '2026-03-01 23:00:00', start = '2026-03-28 23:00:00', end = '2026-10-25 22:59:59', locked_until = '2026-03-15',
  timezone = 'Europe/Berlin', budget = 1234.5, time_budget = 360060, budget_type = 'month', color = '#ff0000', visible = 0 WHERE id = 1;
UPDATE kimai2_projects SET time_budget = 3599, budget = 1000000, billable = 0, number = '1.2.3', order_number = '=1+1',
  order_date = '2026-03-01 05:00:00', start = '1970-01-01 05:00:00', end = '2026-07-01 03:59:59', timezone = 'America/New_York' WHERE id = 2;
INSERT INTO kimai2_projects (id, customer_id, name, number, comment, visible, order_number, order_date, start, end, locked_until,
  timezone, color, time_budget, budget, budget_type, billable, global_activities, created_at)
SELECT 100 + seq, 1 + seq % 3, CONCAT(ELT(1 + seq % 3, 'Project ', 'Änderung ', 'project '), LPAD(seq, 3, '0')), LPAD(seq * 7 % 60, 4, '0'),
  ELT(1 + seq % 4, NULL, 'A note', 'A mobile <b>note</b>', ''), seq % 9 <> 0, IF(seq % 2, CONCAT('O', seq * 11 % 60), NULL),
  IF(seq % 5, '2026-01-10 23:00:00' + INTERVAL seq * 13 % 60 DAY, NULL), IF(seq % 3 = 1, '2026-01-31 23:00:00' + INTERVAL seq * 17 % 60 DAY, NULL),
  IF(seq % 3 < 2, '2026-02-27 22:59:59' + INTERVAL seq * 19 % 60 DAY, NULL), IF(seq % 7 = 0, '2026-02-01' + INTERVAL seq DAY, NULL),
  ELT(1 + seq % 4, 'Europe/Berlin', 'UTC', 'America/New_York', NULL), IF(seq % 5 = 0, '#d2d6de', NULL), (seq % 3) * 5400, (seq % 4) * 99.5,
  IF(seq % 4 = 1, 'month', NULL), seq % 2, 1, '2026-01-05 08:00:00'
FROM seq_1_to_60;
