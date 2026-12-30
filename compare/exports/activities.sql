-- All activities of a search, with all values.
-- /en/admin/activity/export
-- /de/admin/activity/export
-- /ja/admin/activity/export
-- /en/admin/activity/export?orderBy=number&order=DESC
-- /en/admin/activity/export?visibility=3&customers[]=1
-- /en/admin/activity/export?visibility=2
-- /en/admin/activity/export?visibility=3&orderBy=project
-- /en/admin/activity/export?projects[]=1&globalsOnly=0
-- /en/admin/activity/export?globalsOnly=1
-- /en/admin/activity/export?searchTerm=nothing-has-this
-- /en/admin/activity/export?searchTerm=Design&size=10&page=3
-- /en/admin/activity/export?visibility=nonsense&orderBy=nonsense&globalsOnly=x&unknown=1
UPDATE kimai2_activities SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', budget = 12345.678, time_budget = 360000, color = '#ff8800' WHERE id = 1;
UPDATE kimai2_activities SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90, invoice_text = 'Text' WHERE id = 2;
UPDATE kimai2_activities SET budget = 1234.5, number = '=1+1', billable = 0 WHERE id = 3;
INSERT INTO kimai2_activities (id, project_id, name, number, comment, visible, color, time_budget, budget, budget_type, billable, created_at)
SELECT 100 + seq, IF(seq % 4, seq % 4, NULL), CONCAT(ELT(1 + seq % 3, 'Activity ', 'Änderung ', 'activity '), LPAD(seq, 3, '0')), LPAD(seq * 7 % 60, 4, '0'),
  ELT(1 + seq % 4, NULL, 'A note', 'A mobile <b>note</b>', ''), seq % 9 <> 0, IF(seq % 5 = 0, '#d2d6de', NULL), (seq % 3) * 5400, (seq % 5) * 99.5,
  IF(seq % 5 = 1, 'month', NULL), seq % 2, '2026-01-05 08:00:00'
FROM seq_1_to_60;
