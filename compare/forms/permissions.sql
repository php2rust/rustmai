-- Two roles of the application are not stored, and there is a custom role.
INSERT INTO kimai2_roles (id, name) VALUES (501, 'CUSTOM_ROLE');
DELETE FROM kimai2_roles WHERE name = 'ROLE_ADMIN';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES (501, 'create_tag', 1);
