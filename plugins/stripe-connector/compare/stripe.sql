-- The template with the address, and the invoices for the commands.
-- The plugin with the Swiss bill is active on the test server too, and it wants addresses.
UPDATE kimai2_customers SET address_line1 = 'Gasse 1', address_line2 = 'Hauptstrasse 12a', postcode = '3000', city = 'Bern', country = 'CH' WHERE id IN (1, 3);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_SUPER_ADMIN');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'delete_invoice', 1 FROM kimai2_roles WHERE name = 'ROLE_SUPER_ADMIN';
DELETE FROM kimai2_configuration WHERE name = 'invoice.number_format';
INSERT INTO kimai2_configuration (name, value) VALUES ('invoice.number_format', 'P-{cy,5}');
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id, contact, payment_terms, payment_details) VALUES
  (901, 'Pay', 'Invoice', 30, 19, 'default', 'default', 'pay', 'en', 3, NULL, 'Terms', 'CH9300762011623852957'),
  (961, 'Another', 'Invoice', 30, 19, 'default', 'default', 'default', 'en', 3, NULL, NULL, NULL);
INSERT INTO kimai2_invoices (id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat, invoice_filename) VALUES
  (901, 1, 1, 'R-1', '2026-03-02 22:30:00', 'Europe/Berlin', 119, 19, 'EUR', 'new', 14, 19, 'r1.pdf'),
  (902, 1, 1, 'R-2', '2026-03-02 22:30:00', 'UTC', 10, 0, 'EUR', 'pending', 14, 19, 'r2.pdf'),
  (903, 1, 1, 'R-3', '2026-03-02 22:30:00', 'UTC', 10, 0, 'EUR', 'paid', 14, 19, 'r3.pdf'),
  (904, 1, 1, 'R-4', '2026-03-02 22:30:00', 'Asia/Tokyo', 10, 0, 'USD', 'canceled', 14, 19, 'r4.pdf'),
  (905, 1, 1, 'R-5', '2026-03-02 22:30:00', 'UTC', 10.005, 0, 'EUR', 'new', 14, 19, 'r5.pdf'),
  (906, 1, 1, 'R-6', '2026-03-02 22:30:00', 'UTC', 1000, 0, 'JPY', 'new', 14, 19, 'r6.pdf'),
  (907, 1, 1, 'R-7', '2026-03-02 22:30:00', 'UTC', -10, 0, 'EUR', 'new', 14, 19, 'r7.pdf'),
  (908, 1, 1, 'Ü <b>/1', '2026-03-02 22:30:00', 'Pacific/Auckland', 12.3, 0, 'EUR', 'new', 14, 19, 'r8.pdf');
