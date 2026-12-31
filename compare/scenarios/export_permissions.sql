-- The page for the export with other permissions, and the stored search.
-- /en/export/
-- /en/export/?daterange=&performSearch=performSearch
-- /en/export/?daterange=&exported=1&performSearch=performSearch
SET @role = (SELECT id FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD');
SET @user = (SELECT id FROM kimai2_roles WHERE name = 'ROLE_USER');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES
  (@user, 'create_export', 1), (@user, 'view_rate_own_timesheet', 0), (@role, 'create_export', 1),
  (@role, 'edit_export_other_timesheet', 0), (@role, 'view_rate_other_timesheet', 0), (@role, 'create_export_template', 1);
UPDATE kimai2_timesheet SET exported = 1 WHERE id BETWEEN 120 AND 130;
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'search-default', 'ExportQuery', '{"daterange":"","exported":"1","customers":["1"],"unknown":"1"}' FROM kimai2_users WHERE username IN ('lead', 'boss');
