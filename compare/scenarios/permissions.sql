-- The permissions of the roles, with custom roles and changed permissions.
-- signs in
-- /en/admin/permissions
-- /de/admin/permissions
-- /ar/admin/permissions
-- /en/admin/permissions/roles/create
-- /ja/admin/permissions/roles/create
-- /en/admin/permissions/roles/2/view_tag
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD'), ('ROLE_ADMIN'), ('ROLE_SUPER_ADMIN');
INSERT INTO kimai2_roles (id, name) VALUES (501, 'WRITERS'), (502, 'CUSTOM_ROLE'), (503, 'small letters');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES (501, 'create_tag', 1), (501, 'view_tag', 0), (502, 'nothing', 1);
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'role_permissions', name <> 'ROLE_SUPER_ADMIN' FROM kimai2_roles WHERE name IN ('ROLE_TEAMLEAD', 'ROLE_SUPER_ADMIN');
UPDATE kimai2_users SET roles = '["ROLE_TEAMLEAD","WRITERS"]', alias = 'The Lead', color = '#ff0000' WHERE username = 'lead';
UPDATE kimai2_users SET roles = '["CUSTOM_ROLE"]' WHERE username = 'worker';
