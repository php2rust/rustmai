-- The list of the customers, with all their fields and 60 more of them.
-- /en/admin/customer/
-- /en/admin/customer/page/2
-- /en/admin/customer/page/9
-- /en/admin/customer/?visibility=2
-- /en/admin/customer/?visibility=3&size=100
-- /en/admin/customer/?visibility=7
-- /en/admin/customer/?visibility[]=2
-- /en/admin/customer/?country=DE
-- /en/admin/customer/?country=XX
-- /en/admin/customer/?country=&visibility=3&size=20&order=DESC
-- /en/admin/customer/?searchTerm=note
-- /en/admin/customer/?searchTerm=gmbh+!mobile
-- /en/admin/customer/?searchTerm=!note&size=100
-- /en/admin/customer/?searchTerm=color:red
-- /en/admin/customer/?searchTerm=x
-- /en/admin/customer/?orderBy=vat_id&size=100
-- /en/admin/customer/?orderBy=invoice_email&order=DESC&size=100
-- /en/admin/customer/?orderBy=budget&order=DESC
-- /en/admin/customer/?orderBy=city
-- /de/admin/customer/?visibility=3
-- /ja/admin/customer/?visibility=3
UPDATE kimai2_customers SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', company = 'Söhne & GmbH',
  vat_id = 'DE123', contact = 'Contact "One"', address_line1 = 'Street 1', postcode = '10115', city = 'Berlin',
  phone = '+49 1', fax = '+49 2', mobile = '+49 3', email = 'one@example.com', homepage = 'https://example.com/?a=1&b=2',
  invoice_email = 'invoice@example.com', budget = 12345.678, time_budget = 360000, language = 'de_CH' WHERE id = 1;
UPDATE kimai2_customers SET comment = '0', budget = 1000, budget_type = 'month', time_budget = 90 WHERE id = 2;
INSERT INTO kimai2_customers (id, name, number, comment, visible, company, vat_id, country, currency, timezone, color,
  time_budget, budget, billable, language, created_at, invoice_email)
SELECT 100 + seq, CONCAT(ELT(1 + seq % 3, 'Customer ', 'Änderung ', 'company '), LPAD(seq, 3, '0')), LPAD(seq, 4, '0'),
  ELT(1 + seq % 4, NULL, 'A note', 'A mobile note', ''), seq % 9 <> 0, ELT(1 + seq % 2, NULL, 'Test GmbH'),
  CONCAT('V', 100 - seq), ELT(1 + seq % 5, 'DE', 'AT', 'US', 'GB', 'CI'), ELT(1 + seq % 4, 'EUR', 'USD', 'CHF', 'BHD'),
  'UTC', IF(seq % 5 = 0, '#d2d6de', NULL), (seq % 3) * 5400, (seq % 4) * 99.5, seq % 2,
  ELT(1 + seq % 3, 'en', 'pt_BR', 'zh_Hant'), '2026-01-05 08:00:00', CONCAT('i', seq * 7 % 60, '@example.com')
FROM seq_1_to_60;
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (105, 'color', 'blue', 1);
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'columns', 'customer_admin',
  '{"comment":true,"number":true,"company":true,"vat_id":true,"contact":true,"street":true,"city":true,"country":true,"language":true,"currency":true,"phone":true,"fax":true,"mobile":true,"email":true,"homepage":true,"invoice_email":true,"budget":true,"timeBudget":true,"billable":true,"visible":true}'
FROM kimai2_users WHERE username = 'boss';
