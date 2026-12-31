-- The templates with a Swiss account.
DELETE FROM kimai2_configuration WHERE name = 'invoice.number_format';
INSERT INTO kimai2_configuration (name, value) VALUES ('invoice.number_format', '{Y}-{cy,3}');
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language, customer_id, contact, payment_terms, payment_details) VALUES
  (901, 'Swiss page', 'Rechnung', 30, 7.7, 'default', 'default', 'swiss-iban', 'de', 3, 'Kontakt', 'Zahlbar **bald**', 'CH93 0076 2011 6238 5295 7'),
  (902, 'Second page', 'Rechnung', 30, 0, 'short', 'default', 'qr-template', 'fr', 3, NULL, 'Terms', 'CH4431999123000889012/210000'),
  (903, 'Swiss Word', 'Rechnung', 30, 7.7, 'default', 'default', 'bill', 'de', 3, NULL, NULL, 'CH9300762011623852957'),
  (904, 'Workbook', 'Rechnung', 30, 7.7, 'default', 'default', 'sheet', 'de', 3, NULL, NULL, 'CH9300762011623852957'),
  (905, 'Open workbook', 'Rechnung', 30, 7.7, 'default', 'default', 'open', 'de', 3, NULL, NULL, 'CH9300762011623852957');
UPDATE kimai2_customers SET name = 'Käserei  Müller', address_line1 = 'Gasse 1', address_line2 = 'Hauptstrasse 12a', postcode = '3000', city = 'Bern', country = 'CH' WHERE id = 3;
