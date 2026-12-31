-- The document in place of the first two templates of `compare/invoices.py`.
UPDATE kimai2_invoice_templates SET renderer = 'Slovak', language = 'sk' WHERE id IN (961, 962);
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 's_ico', '12345', 1), (1, 's_dic', '678', 1), (1, 's_registration', 'Register <b>', 1), (2, 's_ico', '9', 1), (2, 's_dic', '10', 1);
