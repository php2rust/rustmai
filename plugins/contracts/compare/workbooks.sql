-- The workbook of the contracts.
-- signs in
-- /en/contracts/export
-- /en/contracts/export?visibility=3
-- /en/contracts/export?due=open
-- /en/contracts/export?searchTerm=free
-- /en/contracts/export?orderBy=price&order=DESC
DELETE FROM kimai2_contracts;
DELETE FROM kimai2_contracts_licenses;
INSERT INTO kimai2_contracts_licenses (id, name, vendor, purchase_price, currency, term_months, renewal_date, cancelled_date) VALUES
  (901, 'Office <b>suite', 'Software & Co', 99.5, 'EUR', 12, '2026-06-30', NULL),
  (902, 'Backup', NULL, NULL, 'USD', NULL, NULL, '2026-05-01'),
  (903, 'Zero', 'soft', 1234.5, 'JPY', 1, '2027-01-01', NULL);
INSERT INTO kimai2_contracts (id, customer_id, customer_name, name, comment, start, end, visible, price, term_months, last_invoice_date, invoice_by_email, license_id, created_at, external_id) VALUES
  (901, 1, 'Website customer', 'Hosting', 'Two lines\nof text', '2025-01-31', NULL, 1, 19.9, 1, '2026-01-31', 1, 901, '2025-01-31 22:30:00', NULL),
  (902, NULL, 'Free label', 'Label', NULL, '2024-02-29', '2028-02-28', 1, 1234.56, 12, '2024-02-29', 0, NULL, '2024-02-29 01:00:00', 'EXT-1'),
  (903, 2, NULL, 'Domain <i>', '', NULL, NULL, 1, 0, 24, NULL, 0, 902, NULL, 'EXT-2'),
  (904, 1, 'Website customer', 'End of month', 'x', '2025-08-31', NULL, 1, 5, 6, '2025-08-31', 0, NULL, '2025-08-31 12:00:00', NULL),
  (905, 2, 'Other', 'Not visible', NULL, NULL, NULL, 0, NULL, NULL, '2026-03-01', 0, NULL, '2026-03-01 12:00:00', NULL),
  (906, NULL, 'Free label', 'No invoice yet', NULL, '2026-04-01', NULL, 1, 7.5, 3, NULL, 1, 903, '2026-04-01 12:00:00', NULL),
  (907, 2, 'Other', 'Far away', NULL, '2026-04-01', NULL, 1, 7.5, 120, '2026-12-01', 1, 903, '2026-04-01 12:00:00', NULL);
