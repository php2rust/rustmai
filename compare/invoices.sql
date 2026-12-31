-- The templates for `invoices.py`.
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id, contact, payment_terms, payment_details) VALUES
  (961, 'PDF', 'Invoice', 30, 19, 'default', 'default', 'default', 'en', 1, 'Line 1\nLine 2 <b>', 'Terms **bold**\nnew', 'Bank\nIBAN'),
  (962, 'Page', 'Rechnung', 14, 7.7, 'short', 'date', 'invoice', 'de', 2, NULL, NULL, NULL),
  (963, 'Times', 'Times', 14, 0, 'default', 'date', 'timesheet', 'en', 1, 'Contact', 'Terms', 'Bank'),
  (964, 'Service date', 'Invoice', 14, 19, 'date', 'default', 'service-date', 'fr', 1, 'Contact', 'Terms', 'Bank'),
  (965, 'User', 'Invoice', 14, 19, 'user', 'default', 'invoice', 'ja', 1, NULL, NULL, NULL),
  (966, 'Week', 'Invoice', 14, 19, 'weekly', 'default', 'invoice', 'en_GB', 1, NULL, NULL, NULL),
  (967, 'Word', 'Invoice <b>', 14, 19, 'default', 'default', 'values', 'en', 1, 'Line 1\nLine 2 <b>', 'Terms & more', 'Bank'),
  (968, 'Table', 'Invoice', 14, 19, 'default', 'default', 'table', 'de', 1, 'Line 1\nLine 2 <b>', 'Terms & more', 'Bank'),
  (969, 'Known number', 'Invoice', 14, 19, 'project', 'date', 'values', 'ar', 2, NULL, NULL, NULL),
  (970, 'No renderer', 'Invoice', 14, 19, 'default', 'default', 'missing', 'en', 1, NULL, NULL, NULL),
  (971, 'No calculator', 'Invoice', 14, 19, 'missing', 'default', 'invoice', 'en', 1, NULL, NULL, NULL),
  (972, 'No number', 'Invoice', 14, 19, 'default', 'missing', 'invoice', 'en', 1, NULL, NULL, NULL),
  (973, 'Word without a row', 'Invoice', 14, 19, 'activity', 'default', 'plain', 'de_CH', 1, NULL, NULL, NULL),
  (974, 'Table for projects', 'Invoice', 14, 19, 'project', 'date', 'table', 'ja', 1, NULL, NULL, NULL),
  (975, 'No Word file', 'Invoice', 14, 19, 'project', 'date', 'no-word', 'en', 1, NULL, NULL, NULL),
  (976, 'Own company', 'Invoice', 14, 19, 'price', 'date', 'values', 'sv', NULL, NULL, NULL, NULL),
  (977, 'Open table', 'Open: [invoice]', 14, 19, 'default', 'default', 'open', 'en', 1, 'Line 1\nLine 2 <b>', 'Terms & more', 'Bank'),
  (978, 'Open table for projects', 'Invoice', 14, 19, 'project', 'date', 'open', 'de', 1, NULL, NULL, NULL),
  (979, 'No open table', 'Invoice', 14, 19, 'project', 'date', 'no-table', 'en', 1, NULL, NULL, NULL);
UPDATE kimai2_customers SET address_line1 = 'Street 1', address_line2 = 'Floor 2', postcode = '1234', city = 'Bern', country = 'CH', vat_id = 'DE 1',
  company = 'Company & Co', number = '0001', contact = 'A contact', comment = 'Some\ntext', phone = '1', fax = '2', mobile = '3', email = 'a@example.com',
  homepage = 'https://example.com', invoice_email = 'b@example.com', buyer_reference = 'ref', invoice_text = 'Customer <b>text', budget = 12345.6, time_budget = 360000 WHERE id = 1;
UPDATE kimai2_customers SET address = 'Old\naddress', invoice_template_id = 962 WHERE id = 2;
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'own', 'Customer field', 1);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES (1, 'own', 'Project field', 1);
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES (165, 'own', 'Record field', 1), (107, 'own', 'Record field', 1);
UPDATE kimai2_projects SET order_number = 'O-1', order_date = '2026-03-01 10:00:00', start = '2026-03-02 10:00:00', end = '2026-12-31 10:00:00', number = 'P1', comment = 'Text', invoice_text = 'Project text', budget = 500 WHERE id = 1;
UPDATE kimai2_activities SET number = 'A1', comment = 'Text', invoice_text = 'Activity text', budget = 700 WHERE id = 1;
UPDATE kimai2_timesheet SET fixed_rate = 12.345 WHERE id = 107;
UPDATE kimai2_timesheet SET description = '= 1 + 1\n**bold** & <b>text</b>' WHERE id IN (108, 165, 110);
UPDATE kimai2_users SET alias = 'The Boss', title = 'Chief' WHERE username = 'boss';
INSERT INTO kimai2_invoices (id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat, invoice_filename) VALUES
  (941, 1, 1, '2026/001', '2026-03-02 22:30:00', 'Europe/Berlin', 119, 19, 'EUR', 'new', 14, 19, 'a.pdf'),
  (942, 2, 1, '=1+1', '2026-04-01 03:30:00', 'Asia/Tokyo', 11000, 1000, 'JPY', 'paid', 30, 10, 'c.pdf'),
  (943, 2, 2, '0004', '2026-04-02 03:30:00', 'Asia/Tokyo', 0, 0, 'JPY', 'canceled', 30, 10, 'd.pdf'),
  (944, 3, 1, 'ü', '2025-04-03 03:30:00', 'UTC', -5.255, 0, 'GBP', 'pending', 900, 0, 'e.html');
UPDATE kimai2_invoices SET payment_date = '2026-04-10', comment = 'first\nsecond <b>' WHERE id = 942;
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'delete_invoice', 1 FROM kimai2_roles WHERE name = 'ROLE_SUPER_ADMIN';
