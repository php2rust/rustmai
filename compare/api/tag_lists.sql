-- Tags with different values.
INSERT INTO kimai2_tags (id, name, visible, color) VALUES (3, 'hidden', 0, '#ff0000'), (4, 'Ünused & <b>', 1, NULL), (5, '100%', 1, '#d2d6de'), (6, '東京', 1, NULL);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'view_tag', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'view_tag' AS name UNION SELECT 'delete_tag') p WHERE r.name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_tags (id, name, visible, color) VALUES (7, 'Alpha', 1, NULL), (8, 'a_b', 1, '#112233');
