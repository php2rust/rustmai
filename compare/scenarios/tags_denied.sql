-- A user without a permission for the tags, and a team lead without the deletion.
-- /en/admin/tags/
-- /en/admin/tags/create
-- /en/admin/tags/1/edit
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'view_tag' AS name UNION SELECT 'manage_tag') p WHERE r.name = 'ROLE_TEAMLEAD';
