-- Numbers that two activities can have, and a user without the budgets.
INSERT INTO kimai2_configuration (name, value) VALUES ('activity.number_format', 'A{M}{D}-{ac+10,4}'),
  ('activity.rules.allow_duplicate_number', '1');
UPDATE kimai2_activities SET number = '0007' WHERE id = 2;
UPDATE kimai2_activities SET number = CONCAT('A', DATE_FORMAT(UTC_TIMESTAMP(), '%m%d'), '-0014') WHERE id = 3;
INSERT INTO kimai2_teams (id, name, color) VALUES (3, 'C', NULL);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_SUPER_ADMIN');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, 'budget_activity', 0 FROM kimai2_roles WHERE name = 'ROLE_SUPER_ADMIN';
