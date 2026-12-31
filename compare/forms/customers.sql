-- Teams, a template for invoices, and customers with many values.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' AND t.id < 3 FROM kimai2_users u, kimai2_teams t WHERE u.username IN ('worker', 'lead');
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (1, 1), (1, 3);
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, calculator, number_generator, renderer, language)
VALUES (1, 'Invoice', 'Invoice', 30, 'default', 'default', 'default', 'en'), (2, 'Another', 'Invoice', 30, 'default', 'default', 'default', 'en');
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, time_budget, budget, billable, language, created_at)
VALUES (4, 'Unused', 1, 'DE', 'EUR', 'UTC', 0, 0, 1, 'en', '2026-01-05 08:00:00');
UPDATE kimai2_customers SET number = '0007' WHERE id = 2;
UPDATE kimai2_customers SET number = '0006', address = 'Old street 1\r\n12345 Town', color = '#123456', budget = 1000.5, time_budget = 5400,
  budget_type = 'month', invoice_template_id = 1, invoice_text = 'Text', language = 'de_AT', homepage = 'https://example.com' WHERE id = 3;
-- The value of a plugin that is not there.
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (3, 'own', 'x', 1);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'create_customer' AS name UNION SELECT 'edit_teamlead_customer' UNION SELECT 'permissions_teamlead_customer'
) p WHERE r.name = 'ROLE_TEAMLEAD';
