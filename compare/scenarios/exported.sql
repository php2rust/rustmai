-- The users can change exported records.
-- /en/timesheet/?size=150
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'edit_exported_timesheet' AS name) p
WHERE r.name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
