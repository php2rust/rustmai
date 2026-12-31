ALTER TABLE kimai2_timesheet ADD billable TINYINT(1) DEFAULT 1, ADD category VARCHAR(10) DEFAULT 'work' NOT NULL, ADD modified_at DATETIME DEFAULT NULL;
ALTER TABLE kimai2_invoices CHANGE invoice_filename invoice_filename VARCHAR(150) NOT NULL;
