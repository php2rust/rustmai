-- Customers of teams, a default search, and members who can see customers.
-- /en/admin/customer/
-- /en/admin/customer/?visibility=3
-- /en/admin/customer/?performSearch=1
-- /en/admin/customer/?searchTerm=Tokyo&visibility=3
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, t.id = 1 AND u.username = 'lead' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id < 3;
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, time_budget, budget, billable, language, created_at)
SELECT 100 + seq, CONCAT('Team customer ', seq), 1, '', 'EUR', 'UTC', 3600, 50, 1, 'en', '2026-01-05 08:00:00' FROM seq_1_to_3;
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1), (1, 2), (2, 2), (101, 1), (102, 3);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_team_customer' AS name UNION SELECT 'time_team_customer' UNION SELECT 'edit_team_customer'
  UNION SELECT 'permissions_teamlead_customer' UNION SELECT 'view_project' UNION SELECT 'create_project'
) p WHERE r.name = 'ROLE_USER';
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'search-default', 'CustomerQuery', '{"searchTerm":"customer","visibility":"1","size":"25","order":"DESC","orderBy":"name","old":"x"}'
FROM kimai2_users WHERE username IN ('worker', 'boss');
