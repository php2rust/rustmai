-- The expenses of all users. Only the super administrator has the permissions.
-- signs in
-- /expenses
-- /expenses/create
-- /expenses/901/edit
-- /expenses/902/edit
-- /expenses/903/edit
-- /expenses/904/edit
-- /expenses/906/edit
-- /expenses/99999/edit
-- /expenses/901/delete
-- /expenses/categories
-- /expenses/categories/create
-- /expenses/categories/901/edit
-- /expenses/categories/902/edit
-- /expenses/categories/1/edit
-- /expenses/categories/99999/edit
-- /en/homepage
-- /en/admin/permissions
DELETE FROM kimai2_kimai_expenses_community;
DELETE FROM kimai2_kimai_expenses_community_category;
INSERT INTO kimai2_kimai_expenses_community_category (id, name, unit, default_cost, visible, help_text, description) VALUES
  (1, 'Mileage', 'mile', 0.7, 1, 'Enter the number of business miles driven.', 'Business mileage'),
  (901, 'Hotel <b>', 'night', 99.5, 1, 'Help\nwith two lines', NULL),
  (902, 'Hidden', 'item', 1.2345, 0, NULL, 'Old & closed'),
  (903, 'Zero', 'km', 0, 1, NULL, '');
INSERT INTO kimai2_kimai_expenses_community (id, date, category_id, user_id, customer_id, project_id, activity_id, quantity, cost, description, billable, exported) VALUES
  (901, '2026-03-10 08:30:00', 901, 2, 1, 1, 1, 2, 99.5, 'Two nights\nin <b>Berlin</b>', 1, 0),
  (902, '2026-03-11 23:30:00', 1, 2, NULL, 1, NULL, 47.5, 0.7, NULL, 1, 0),
  (903, '2026-03-12 12:00:00', 1, 1, 2, 2, 2, 1234.5678, 0.6725, 'Other user', 1, 0),
  (904, '2026-03-13 12:00:00', 902, 2, 1, 1, 1, 1, 1.2345, '', 1, 1),
  (905, '2026-03-14 12:00:00', 901, 1, 2, 1, NULL, 1, 10, 'Another customer than the project', 1, 0),
  (906, '2026-03-15 12:00:00', 1, 1, NULL, NULL, NULL, 3, 0, 'Without a project', 1, 0),
  (907, '2026-03-16 12:00:00', 901, 1, 1, 1, 2, 1, 5000, 'Not billable', 0, 0),
  (908, '2026-05-20 12:00:00', 901, 1, 1, 1, 2, 1, 7, 'In May', 1, 0);

-- The other users have most of the permissions.
-- signs in
-- /expenses
-- /expenses/create
-- /expenses/901/edit
-- /expenses/902/edit
-- /expenses/903/edit
-- /expenses/904/edit
-- /expenses/906/edit
-- /expenses/99999/edit
-- /expenses/901/delete
-- /expenses/categories
-- /expenses/categories/create
-- /expenses/categories/901/edit
-- /expenses/categories/902/edit
-- /expenses/categories/1/edit
-- /expenses/categories/99999/edit
-- /en/homepage
DELETE FROM kimai2_kimai_expenses_community;
DELETE FROM kimai2_kimai_expenses_community_category;
INSERT INTO kimai2_kimai_expenses_community_category (id, name, unit, default_cost, visible, help_text, description) VALUES
  (1, 'Mileage', 'mile', 0.7, 1, 'Enter the number of business miles driven.', 'Business mileage'),
  (901, 'Hotel <b>', 'night', 99.5, 1, 'Help\nwith two lines', NULL),
  (902, 'Hidden', 'item', 1.2345, 0, NULL, 'Old & closed'),
  (903, 'Zero', 'km', 0, 1, NULL, '');
INSERT INTO kimai2_kimai_expenses_community (id, date, category_id, user_id, customer_id, project_id, activity_id, quantity, cost, description, billable, exported) VALUES
  (901, '2026-03-10 08:30:00', 901, 2, 1, 1, 1, 2, 99.5, 'Two nights\nin <b>Berlin</b>', 1, 0),
  (902, '2026-03-11 23:30:00', 1, 2, NULL, 1, NULL, 47.5, 0.7, NULL, 1, 0),
  (903, '2026-03-12 12:00:00', 1, 1, 2, 2, 2, 1234.5678, 0.6725, 'Other user', 1, 0),
  (904, '2026-03-13 12:00:00', 902, 2, 1, 1, 1, 1, 1.2345, '', 1, 1),
  (905, '2026-03-14 12:00:00', 901, 1, 2, 1, NULL, 1, 10, 'Another customer than the project', 1, 0),
  (906, '2026-03-15 12:00:00', 1, 1, NULL, NULL, NULL, 3, 0, 'Without a project', 1, 0),
  (907, '2026-03-16 12:00:00', 901, 1, 1, 1, 2, 1, 5000, 'Not billable', 0, 0),
  (908, '2026-05-20 12:00:00', 901, 1, 1, 1, 2, 1, 7, 'In May', 1, 0);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, CONCAT(action, '_kimai_expenses_community'), 1 FROM kimai2_roles
JOIN (SELECT 'view' AS action UNION SELECT 'create' UNION SELECT 'edit' UNION SELECT 'delete') AS actions
WHERE name IN ('ROLE_USER', 'ROLE_TEAMLEAD');

-- No expense and no category.
-- signs in
-- /expenses
-- /expenses/create
-- /expenses/categories
DELETE FROM kimai2_kimai_expenses_community;
DELETE FROM kimai2_kimai_expenses_community_category;
