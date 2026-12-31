UPDATE kimai2_invoice_templates SET renderer = 'default' WHERE renderer IN ('export', 'open-spreadsheet', 'spreadsheet');
ALTER TABLE kimai2_invoice_templates ADD vat_id VARCHAR(50) DEFAULT NULL, ADD contact LONGTEXT DEFAULT NULL, ADD payment_details LONGTEXT DEFAULT NULL;
ALTER TABLE kimai2_customers ADD vat_id VARCHAR(50) DEFAULT NULL;
