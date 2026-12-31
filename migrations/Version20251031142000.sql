ALTER TABLE kimai2_customers ADD address_line1 VARCHAR(150) DEFAULT NULL, ADD address_line2 VARCHAR(150) DEFAULT NULL, ADD address_line3 VARCHAR(150) DEFAULT NULL, ADD postcode VARCHAR(20) DEFAULT NULL, ADD city VARCHAR(50) DEFAULT NULL, ADD buyer_reference VARCHAR(50) DEFAULT NULL;
ALTER TABLE kimai2_invoice_templates ADD customer_id INT DEFAULT NULL;
ALTER TABLE kimai2_invoice_templates MODIFY company VARCHAR(255) NULL;
ALTER TABLE kimai2_invoice_templates ADD CONSTRAINT FK_1626CFE99395C3F3 FOREIGN KEY (customer_id) REFERENCES kimai2_customers (id) ON DELETE SET NULL;
CREATE INDEX IDX_1626CFE99395C3F3 ON kimai2_invoice_templates (customer_id);
