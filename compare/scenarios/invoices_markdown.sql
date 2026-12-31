-- The page that makes invoices, with Markdown and for a user with the own records.
-- signs in
-- /en/invoice/?daterange=&template=931
-- /en/timesheet/
INSERT INTO kimai2_invoice_templates (id, name, title, due_days, vat, calculator, number_generator, renderer, language) VALUES
  (931, 'Default', 'Invoice', 30, 19, 'default', 'default', 'default', 'en');
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.markdown_content', '1'), ('invoice.rounding_mode', 'decimal');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT id, 'view_invoice', 1 FROM kimai2_roles WHERE name = 'ROLE_USER' UNION SELECT id, 'create_invoice', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
UPDATE kimai2_timesheet SET description = '# Title\n**bold** <i>text</i> [link](https://example.com)\n\n* one\n* two\n\n`code`\n\n| a | b |\n|---|---|\n| 1 | 2 |' WHERE id IN (3, 108, 110, 165, 170, 175, 179);
UPDATE kimai2_timesheet SET description = TRIM(description);
