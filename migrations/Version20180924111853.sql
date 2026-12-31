UPDATE kimai2_invoice_templates SET name=SUBSTRING(name, 1, 60);
ALTER TABLE kimai2_invoice_templates CHANGE name name VARCHAR(60) NOT NULL, CHANGE vat vat DOUBLE PRECISION DEFAULT 0;
