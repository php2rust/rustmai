-- Other values for a new customer, and numbers that two customers can have.
INSERT INTO kimai2_configuration (name, value) VALUES ('defaults.customer.timezone', 'America/New_York'),
  ('defaults.customer.country', 'US'), ('defaults.customer.currency', 'USD'), ('customer.number_format', 'C-{Y}{M}{D}-{cc+10,5}'),
  ('customer.rules.allow_duplicate_number', '1'), ('theme.color_choices', 'Red|#ff0000,,#00ff00,|#0000ff,Same|#ff0000,Gray|#d2d6de,Red|#aa0000');
UPDATE kimai2_customers SET number = '0007', color = '#0000ff' WHERE id = 2;
UPDATE kimai2_customers SET number = CONCAT('C-', DATE_FORMAT(UTC_TIMESTAMP(), '%Y%m%d'), '-00015') WHERE id = 3;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_SUPER_ADMIN');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'budget_customer', 0 FROM kimai2_roles WHERE name = 'ROLE_SUPER_ADMIN';
