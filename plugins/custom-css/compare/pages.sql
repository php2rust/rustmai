-- The page for the rules, and the pages that show parts of the plugin.
-- signs in
-- /en/custom-css
-- /de/custom-css
-- /en/admin/permissions
-- /en/admin/plugins
-- /en/dashboard/
-- A user can change the rules, but the prepared ones are not there.
-- signs in
-- /en/custom-css
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'edit_custom_css', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
