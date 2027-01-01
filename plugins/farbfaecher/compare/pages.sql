-- The forms with the field for a color.
-- signs in
-- /en/admin/customer/901/edit
-- /en/admin/customer/903/edit
-- /de/admin/customer/create
-- /en/admin/project/901/edit
-- /de/admin/project/903/edit
-- /en/admin/project/create
-- /en/admin/activity/901/edit
-- /en/admin/activity/902/edit
-- /en/admin/activity/create
-- /en/admin/customer/901/details
-- /en/admin/project/901/details
-- /en/admin/customer/
-- /en/admin/permissions
-- /en/admin/system-config/
-- /de/admin/system-config/edit/farbfaecher
-- /en/admin/tags/create
-- /en/admin/teams/create
-- /en/login
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone, color) VALUES
  (901, 'Ada & Söhne', 1, 'DE', 'EUR', 'Europe/Berlin', '#3987e5'), (902, 'beta', 1, 'DE', 'EUR', 'Europe/Berlin', '#3a88e4'),
  (903, 'Gamma <b>', 1, 'DE', 'EUR', 'Europe/Berlin', NULL), (904, 'Hidden', 0, 'DE', 'EUR', 'Europe/Berlin', '#3987e5');
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, color, timezone, billable, global_activities) VALUES
  (901, 901, 'One', 1, 0, 0, '#3987e5', 'Europe/Berlin', 1, 1), (902, 901, 'Two', 1, 0, 0, '#3a89e3', 'Europe/Berlin', 1, 1),
  (903, 902, 'Three', 1, 0, 0, NULL, 'Europe/Berlin', 1, 1);
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, color, billable) VALUES
  (901, 901, 'Work', 1, 0, 0, '#e53935', 1), (902, NULL, 'Rest', 1, 0, 0, NULL, 1), (903, NULL, 'Travel', 1, 0, 0, '#e53a35', 1);
