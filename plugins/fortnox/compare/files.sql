-- The ZIP files with the reports of all projects.
-- /en/admin/fortnox/export?month=2026-03
-- /sv/admin/fortnox/export?month=2026-04&billableOnly=1
-- /en/admin/fortnox/export?begin=2026-03-01&end=2026-06-30&notExportedOnly=1
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, billable) VALUES (601, 'Zoë, €5 „x“ Łódź ß', 1, 'DE', 'EUR', 'UTC', 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES
  (601, 601, 'Same - name', 1, 0, 0, 1, 1), (602, 601, 'Same_name', 1, 0, 0, 1, 1), (603, 601, '½ ™', 0, 0, 0, 1, 1);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, billable, timezone, date_tz, description)
SELECT 2, 1, p.id, '2026-03-04 08:00:00', '2026-03-04 09:00:00', 3600 + p.id, 0, 1, 'UTC', '2026-03-04', 'Some <b>words</b>\nand a line' FROM kimai2_projects p WHERE p.id > 600;
