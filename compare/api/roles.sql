-- Custom roles, of which one is a part of the name of another one.
INSERT INTO kimai2_roles (id, name) VALUES (501, 'WRITERS'), (502, 'WRITERS_ALL'), (503, 'small letters');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES (501, 'create_tag', 1), (502, 'view_tag', 0);
UPDATE kimai2_users SET roles = '["ROLE_TEAMLEAD","WRITERS","WRITERS_ALL"]' WHERE username = 'lead';
UPDATE kimai2_users SET roles = '["WRITERS","small letters"]', enabled = 1 WHERE username = 'worker';
