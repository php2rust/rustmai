-- The list of the tags. A user can only read it, and a team lead can also delete.
-- /en/admin/tags/
-- /en/admin/tags/page/2?size=10
-- /en/admin/tags/page/9
-- /en/admin/tags/?size=10
-- /en/admin/tags/?visibility=2
-- /en/admin/tags/?visibility=3&size=100
-- /en/admin/tags/?visibility=7
-- /en/admin/tags/?searchTerm=en
-- /en/admin/tags/?searchTerm=100%25
-- /en/admin/tags/?searchTerm=!en
-- /en/admin/tags/?searchTerm=a:b
-- /en/admin/tags/?searchTerm=a:b+tag
-- /en/admin/tags/?searchTerm=nothing-has-this
-- /en/admin/tags/?orderBy=amount&order=DESC
-- /en/admin/tags/?orderBy=amount&size=20
-- /en/admin/tags/?orderBy=name&order=DESC
-- /en/admin/tags/?orderBy=visible&order=DESC
-- /en/admin/tags/?orderBy=nope&order=nope
-- /en/admin/tags/?searchTerm[]=a&unknown=1
-- /de/admin/tags/
-- /ja/admin/tags/?visibility=3
-- /ar/admin/tags/
-- /en/admin/tags/1/edit
-- /en/admin/tags/99/edit
-- /en/admin/tags/create
INSERT INTO kimai2_tags (id, name, visible, color) VALUES (3, 'hidden', 0, '#ff0000'), (4, 'Ünused & <b>', 1, NULL), (5, '100%', 1, '#d2d6de'), (6, '東京', 1, NULL);
INSERT INTO kimai2_tags (id, name, visible) SELECT 1000 + seq, CONCAT('tag ', seq), 1 FROM seq_1_to_60;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'view_tag', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (SELECT 'view_tag' AS name UNION SELECT 'delete_tag') p WHERE r.name = 'ROLE_TEAMLEAD';
