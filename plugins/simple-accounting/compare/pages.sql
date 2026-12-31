-- The page of each project, with and without amounts.
-- signs in
-- /en/simple-accounting/
-- /es/simple-accounting/
-- /en/simple-accounting/project/1
-- /es/simple-accounting/project/1
-- /en/simple-accounting/project/2
-- /en/simple-accounting/project/99999
-- /en/timesheet/
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_invoice', 1 FROM kimai2_roles ON DUPLICATE KEY UPDATE allowed = 1;
UPDATE kimai2_timesheet SET rate = 100.255 * id, billable = id % 3 > 0, exported = id % 2;
DELETE FROM kimai2_partial_billing_entry;
INSERT INTO kimai2_partial_billing_entry (project_id, amount, created_at, comment) VALUES
  (1, 1250.5, '2026-01-31 23:30:00', 'First <b>part</b>'),
  (1, 0.125, '2026-03-01 00:00:00', NULL),
  (1, -20, '2026-02-01 12:00:00', 'Line 1\nLine 2 "quoted" ''text'''),
  (1, 1e9, '2025-12-31 15:00:00', '');
