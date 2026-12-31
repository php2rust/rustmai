-- The stored invoices and their templates.
-- signs in
-- /en/invoice/show
-- /en/invoice/show/2?size=5
-- /en/invoice/show/9?size=5
-- /en/invoice/show?id=941
-- /en/invoice/show?id=999
-- /en/invoice/show?daterange=2026-03-01+-+2026-03-31
-- /en/invoice/show?customers[]=2
-- /en/invoice/show?status[]=paid&status[]=canceled
-- /en/invoice/show?status[]=other
-- /en/invoice/show?users[]=2
-- /en/invoice/show?searchTerm=text
-- /en/invoice/show?searchTerm=tokyo
-- /en/invoice/show?orderBy=invoice.number&order=ASC
-- /en/invoice/show?orderBy=status&order=ASC
-- /en/invoice/show?orderBy=total_rate&order=DESC
-- /en/invoice/show?orderBy=date&order=ASC
-- /de/invoice/show
-- /en/invoice/edit/941
-- /en/invoice/edit/946
-- /en/invoice/edit/999
-- /en/invoice/mark-paid/942
-- /en/invoice/mark-paid/943
-- /en/invoice/download/941
-- /en/invoice/template
-- /en/invoice/template/2
-- /de/invoice/template
-- /en/invoice/template/931/edit
-- /de/invoice/template/932/edit
-- /en/invoice/template/create
-- /en/invoice/template/create/932
-- /en/invoice/template/999/edit
-- /en/invoice/document_upload
-- /en/invoice/document_download/x
-- /en/invoice/document_download/invoice
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id, address, contact, payment_terms, payment_details) VALUES
  (931, 'Default', 'Invoice', 30, 19, 'default', 'default', 'default', 'en', 1, 'Own\naddress', 'Line 1\nLine 2 <b>', 'Terms', 'Bank'),
  (932, 'Short <b>', 'Rechnung', 14, 7.7, 'short', 'date', 'invoice', 'de', 2, NULL, NULL, NULL, NULL),
  (933, 'Unknown', 'Invoice', 14, 0, 'missing', 'missing', 'missing', 'xx', NULL, NULL, NULL, NULL, NULL);
UPDATE kimai2_customers SET address_line1 = 'Street 1', postcode = '1234', city = 'Bern', vat_id = 'DE 1', company = 'Company' WHERE id = 1;
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
INSERT INTO kimai2_invoices (id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat, invoice_filename, payment_date, comment) VALUES
  (941, 1, @lead, '2026/001', '2026-03-02 22:30:00', 'Europe/Berlin', 119, 19, 'EUR', 'new', 14, 19, 'a.pdf', NULL, 'Some <b>text'),
  (942, 1, @lead, '2026/002', '2026-03-31 22:30:00', 'Europe/Berlin', 1234.5, 197.11, 'EUR', 'pending', 0, 19, 'b.pdf', NULL, NULL),
  (943, 2, 1, '2026/003', '2026-04-01 03:30:00', 'Asia/Tokyo', 11000, 1000, 'JPY', 'paid', 30, 10, 'c.pdf', '2026-04-10', NULL),
  (944, 2, 2, '2026/004', '2026-04-02 03:30:00', 'Asia/Tokyo', 0, 0, 'JPY', 'canceled', 30, 10, 'd.pdf', NULL, NULL),
  (945, 3, 1, '2026/005', '2026-04-03 03:30:00', 'UTC', -5.255, 0, 'GBP', 'new', 900, 0, 'e.html', NULL, NULL),
  (946, 1, 1, 'ü', '2026-04-04 03:30:00', 'UTC', 5, 0, 'XXX', 'pending', 900, 0, 'f.html', '2026-04-11', NULL);
