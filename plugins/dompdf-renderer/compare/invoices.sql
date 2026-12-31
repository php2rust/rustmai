-- The documents in place of the first three templates of `compare/invoices.py`.
UPDATE kimai2_invoice_templates SET renderer = 'default-dompdf', language = 'de' WHERE id = 961;
UPDATE kimai2_invoice_templates SET renderer = 'test-default', language = 'en' WHERE id = 962;
UPDATE kimai2_invoice_templates SET renderer = 'awesome-dompdf', language = 'fr' WHERE id = 963;
