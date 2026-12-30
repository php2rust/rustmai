-- The users can only read their records.
-- /en/timesheet/?size=150
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 0 FROM kimai2_roles r, (
  SELECT 'view_rate_own_timesheet' AS name UNION SELECT 'edit_own_timesheet' UNION SELECT 'delete_own_timesheet'
  UNION SELECT 'create_own_timesheet' UNION SELECT 'export_own_timesheet' UNION SELECT 'stop_own_timesheet'
) p
WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
