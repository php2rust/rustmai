-- Open and billed records, and users who can change some of them.
UPDATE kimai2_timesheet SET exported = (id % 4 = 0);
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = 0 WHERE id % 13 = 0;
UPDATE kimai2_timesheet SET rate = 0, duration = 0, end_time = start_time WHERE id % 29 = 0 AND end_time IS NOT NULL;
UPDATE kimai2_timesheet SET billable = 0 WHERE id % 11 = 0;
UPDATE kimai2_timesheet SET description = NULL WHERE id % 7 = 0;
UPDATE kimai2_timesheet SET description = '<b>bold</b> & more' WHERE id % 9 = 0;
UPDATE kimai2_customers SET currency = ELT(id, 'EUR', 'JPY', 'USD');
UPDATE kimai2_customers SET name = '=1+1 "Söhne"' WHERE id = 2;
INSERT INTO kimai2_configuration (name, value) VALUES ('abrechnung.update_check', '0');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_invoice' AS name UNION SELECT 'edit_export_own_timesheet' UNION SELECT 'create_export'
) p WHERE r.name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, p.allowed FROM kimai2_roles r, (
  SELECT 'view_invoice' AS name, 1 AS allowed UNION SELECT 'edit_export_other_timesheet', 1
  UNION SELECT 'view_rate_other_timesheet', 0 UNION SELECT 'edit_exported_timesheet', 1
) p WHERE r.name = 'ROLE_TEAMLEAD';
