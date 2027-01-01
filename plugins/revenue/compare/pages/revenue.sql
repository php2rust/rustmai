-- The revenue with all filters.
-- signs in
-- /en/invoice/revenue
-- /de/invoice/revenue
-- /en/invoice/revenue?year=2026
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /de/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-09-30&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=2026-10-01+-+2026-10-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=new&status%5B%5D=pending
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=unpaid
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=partial
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=written_off
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=x
-- /en/invoice/revenue?daterange=x&status%5B%5D=paid&status%5B%5D=partial
-- /en/invoice/revenue?status%5B%5D=paid
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=tax&filters%5B0%5D%5BcommentMode%5D=only
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=tax&filters%5B0%5D%5BcommentMode%5D=exclude
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=tax%2A
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=TAX+%2A
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=%C3%BCber
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=S%C3%B6hne
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=nothing
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Buser%5D=2&filters%5B0%5D%5BuserMode%5D=only
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Buser%5D=2&filters%5B0%5D%5BuserMode%5D=exclude
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Buser%5D=77
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=tax&filters%5B1%5D%5Buser%5D=2&filters%5B1%5D%5Bcosts%5D=1.190%2C50
-- /de/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcomment%5D=tax&filters%5B0%5D%5Bcosts%5D=10&filters%5B3%5D%5Bcomment%5D=tax&filters%5B3%5D%5BcommentMode%5D=exclude&filters%5B5%5D%5Bcosts%5D=7%2C5
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcosts%5D=100
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcosts%5D=-1
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5Bcosts%5D=abc
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&filters%5B0%5D%5BuserMode%5D=x&filters%5B0%5D%5Bcomment%5D=tax
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&comment=tax&userMode=only&user=2
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&year=2025
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&year=1999
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled&year=x
-- /en/invoice/revenue?daterange=9%2F1%2F2026+-+10%2F31%2F2026&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /de/invoice/revenue?daterange=1.9.2026+-+31.10.2026&status%5B%5D=paid&status%5B%5D=partial&status%5B%5D=new&status%5B%5D=pending&status%5B%5D=written_off&status%5B%5D=canceled
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-12-31&status%5B%5D=paid&status%5B%5D=unpaid&status%5B%5D=new
-- /en/invoice/revenue?daterange=2026-09-01+-+2026-09-30&status%5B%5D=paid&status%5B%5D=partial&filters=
-- /en/invoice/revenue?daterange=2026-09-15+-+2026-09-15&status%5B%5D=paid&status%5B%5D=partial
INSERT INTO kimai2_invoices (id, customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat, invoice_filename, payment_date, comment) VALUES
  (9801, 1, 1, 'R-01', '2026-09-02 08:00:00', 'Europe/Berlin', 1190, 190, 'EUR', 'new', 14, 19, 'r9801.pdf', NULL, 'Tax advice'),
  (9802, 1, 1, 'R-02', '2026-09-03 08:00:00', 'Europe/Berlin', 595, 95, 'EUR', 'pending', 14, 19, 'a.pdf', NULL, NULL),
  (9803, 1, 2, 'R-03', '2026-09-04 08:00:00', 'Europe/Berlin', 1190, 190, 'EUR', 'paid', 14, 19, 'r9803.pdf', '2026-09-20', 'Taxi <b>ride</b>'),
  (9804, 1, 2, 'R-04', '2026-09-05 08:00:00', 'Europe/Berlin', 1000, 159.66, 'EUR', 'pending', 14, 19, 'r9804.pdf', NULL, NULL),
  (9805, 2, 1, 'R-05', '2026-09-06 03:30:00', 'Asia/Tokyo', 11000, 1000, 'JPY', 'paid', 14, 19, 'r9805.pdf', '2026-10-05', 'tax-office'),
  (9806, 1, 1, 'R-06', '2026-09-07 08:00:00', 'Europe/Berlin', 500, 79.83, 'EUR', 'paid', 14, 19, 'r9806.pdf', '2026-09-25', NULL),
  (9807, 1, 1, 'R-07', '2026-09-08 08:00:00', 'Europe/Berlin', 100, 15.97, 'EUR', 'paid', 14, 19, 'r9807.pdf', '2026-10-01', 'interest'),
  (9808, 1, 1, 'R-08', '2026-09-09 08:00:00', 'Europe/Berlin', 238, 38, 'EUR', 'canceled', 14, 19, 'r9808.pdf', NULL, 'never paid'),
  (9809, 1, 1, 'R-09', '2026-09-10 08:00:00', 'Europe/Berlin', 238, 38, 'EUR', 'canceled', 14, 19, 'r9809.pdf', '2026-09-22', NULL),
  (9810, 1, 2, 'R-10', '2026-09-11 08:00:00', 'Europe/Berlin', 119, 19, 'EUR', 'canceled', 14, 19, 'r9810.pdf', NULL, 'Insolvent'),
  (9811, 1, 2, 'R-11', '2026-09-12 08:00:00', 'Europe/Berlin', 476, 76, 'EUR', 'paid', 14, 19, 'r9811.pdf', '2026-09-30', 'Dispute'),
  (9812, 1, 1, 'R-12', '2026-09-13 08:00:00', 'Europe/Berlin', 1190, 190, 'EUR', 'paid', 14, 19, 'r9812.pdf', '2026-09-28', NULL),
  (9813, 1, 1, 'R-13', '2026-10-02 08:00:00', 'Europe/Berlin', -119, -19, 'EUR', 'pending', 14, 19, 'c.html', NULL, NULL),
  (9814, 1, 1, 'R-14', '2026-09-14 08:00:00', 'Europe/Berlin', 595, 95, 'EUR', 'pending', 14, 19, 'r9814.pdf', NULL, NULL),
  (9815, 1, 2, 'R-15', '2026-10-03 08:00:00', 'Europe/Berlin', -119, -19, 'EUR', 'paid', 14, 19, 'r9815.pdf', '2026-10-04', NULL),
  (9816, 2, 1, 'R-16', '2026-09-15 08:00:00', 'Europe/Berlin', 238, 38, 'EUR', 'canceled', 14, 19, 'r9816.pdf', NULL, NULL),
  (9817, 2, 1, 'R-17', '2026-10-05 08:00:00', 'Europe/Berlin', -238, -38, 'EUR', 'canceled', 14, 19, 'r9817.pdf', NULL, NULL),
  (9818, 1, 1, 'R-18', '2026-09-16 08:00:00', 'Europe/Berlin', 357, 57, 'EUR', 'paid', 14, 19, 'r9818.pdf', '2026-09-29', NULL),
  (9819, 1, 1, 'R-19', '2026-10-06 08:00:00', 'Europe/Berlin', -119, -19, 'EUR', 'paid', 14, 19, 'r9819.pdf', '2026-10-12', NULL),
  (9820, 1, 1, 'R-20', '2026-10-07 08:00:00', 'Europe/Berlin', -59.5, -9.5, 'EUR', 'new', 14, 19, 'r9820.pdf', NULL, NULL),
  (9821, 1, 1, 'R-21', '2026-10-08 08:00:00', 'Europe/Berlin', -50, -7.98, 'EUR', 'pending', 14, 19, 'r9821.pdf', NULL, NULL),
  (9822, 1, 1, 'R-22', '2026-10-09 08:00:00', 'Europe/Berlin', -25, -3.99, 'EUR', 'pending', 14, 19, 'r9822.pdf', NULL, NULL),
  (9823, 3, 3, 'R-23', '2026-09-17 08:00:00', 'Europe/Berlin', 60, 10, 'GBP', 'pending', 14, 19, 'r9823.pdf', '2026-09-18', NULL),
  (9824, 1, 3, 'R-24', '2026-09-18 08:00:00', 'Europe/Berlin', 60, 9.58, 'EUR', 'paid', 14, 19, 'r9824.pdf', NULL, NULL),
  (9825, 1, 3, 'R-25', '2026-09-19 08:00:00', 'Europe/Berlin', 300, 47.9, 'EUR', 'pending', 14, 19, 'r9825.pdf', '2026-09-21', NULL),
  (9826, 1, 3, 'R-26', '2026-09-20 08:00:00', 'Europe/Berlin', 300, 47.9, 'EUR', 'pending', 14, 19, 'r9826.pdf', NULL, NULL),
  (9827, 1, 1, 'R-27', '2026-01-05 08:00:00', 'UTC', 0, 0, 'EUR', 'new', 14, 19, 'r9827.pdf', NULL, NULL),
  (9828, 1, 1, 'R-28', '2026-09-30 23:30:00', 'UTC', 119, 19, 'EUR', 'new', 14, 19, 'r9828.pdf', NULL, 'Über tax*'),
  (9829, 1, 1, 'R-29', '2026-09-21 08:00:00', 'Europe/Berlin', 119, 19, 'EUR', 'canceled', 14, 19, 'r9829.pdf', NULL, NULL);
INSERT INTO kimai2_invoices_meta (id, invoice_id, name, value, visible) VALUES
  (99001, 9802, 'paid_amount', '0.00', 1),
  (99002, 9802, 'open_amount', '595.00', 1),
  (99003, 9803, 'paid_amount', '1190.00', 1),
  (99004, 9803, 'open_amount', '0.00', 1),
  (99005, 9804, 'paid_amount', '300.00', 1),
  (99006, 9804, 'open_amount', '700.00', 1),
  (99007, 9804, 'payment_history', '[{"date":"2026-09-10","amount":"100.00"},{"date":"2026-10-11","amount":"200.00"}]', 0),
  (99008, 9805, 'paid_amount', '11000.00', 1),
  (99009, 9805, 'open_amount', '0.00', 1),
  (99010, 9805, 'payment_history', '[{"date":"2026-09-15","amount":"5000.00"},{"date":"2026-10-05","amount":"6000.00"}]', 0),
  (99011, 9806, 'paid_amount', '500.00', 1),
  (99012, 9806, 'open_amount', '0.00', 1),
  (99013, 9806, 'payment_history', '[{"date":"2026-09-10","amount":"200.00"},{"date":"2026-09-25","amount":"300.00"}]', 0),
  (99014, 9807, 'paid_amount', '112.50', 1),
  (99015, 9807, 'open_amount', '0.00', 1),
  (99016, 9807, 'payment_history', '[{"date":"2026-09-30","amount":"100.00"},{"date":"2026-10-01","amount":"12.50"}]', 0),
  (99017, 9809, 'paid_amount', '238.00', 1),
  (99018, 9809, 'open_amount', '0.00', 1),
  (99019, 9810, 'paid_amount', '0.00', 1),
  (99020, 9810, 'open_amount', '0.00', 1),
  (99021, 9810, 'write_off_amount', '119.00', 1),
  (99022, 9810, 'write_off_date', '2026-10-20', 0),
  (99023, 9811, 'paid_amount', '400.00', 1),
  (99024, 9811, 'open_amount', '0.00', 1),
  (99025, 9811, 'write_off_amount', '76.00', 1),
  (99026, 9811, 'write_off_date', '2026-11-02', 0),
  (99027, 9811, 'payment_history', '[{"date":"2026-09-30","amount":"400.00"}]', 0),
  (99028, 9812, 'paid_amount', '1190.00', 1),
  (99029, 9812, 'open_amount', '0.00', 1),
  (99030, 9812, 'correction_note', 'Corrected by: R-13', 1),
  (99031, 9813, 'paid_amount', '0.00', 1),
  (99032, 9813, 'open_amount', '-119.00', 1),
  (99033, 9813, 'correction_of', '9812', 0),
  (99034, 9813, 'correction_note', 'Corrects: R-12', 1),
  (99035, 9814, 'paid_amount', '0.00', 1),
  (99036, 9814, 'open_amount', '476.00', 1),
  (99037, 9814, 'correction_note', 'Corrected by: R-15', 1),
  (99038, 9815, 'paid_amount', '0.00', 1),
  (99039, 9815, 'open_amount', '0.00', 1),
  (99040, 9815, 'correction_of', '9814', 0),
  (99041, 9815, 'correction_note', 'Corrects: R-14', 1),
  (99042, 9816, 'paid_amount', '0.00', 1),
  (99043, 9816, 'open_amount', '0.00', 1),
  (99044, 9816, 'correction_note', 'Corrected by: R-17', 1),
  (99045, 9817, 'paid_amount', '0.00', 1),
  (99046, 9817, 'open_amount', '0.00', 1),
  (99047, 9817, 'correction_of', '9816', 0),
  (99048, 9817, 'correction_note', 'Corrects: R-16', 1),
  (99049, 9818, 'paid_amount', '357.00', 1),
  (99050, 9818, 'open_amount', '0.00', 1),
  (99051, 9818, 'correction_note', 'Corrected by: R-19, R-20', 1),
  (99052, 9819, 'paid_amount', '-119.00', 1),
  (99053, 9819, 'open_amount', '0.00', 1),
  (99054, 9819, 'correction_of', '9818', 0),
  (99055, 9819, 'correction_note', 'Corrects: R-18', 1),
  (99056, 9820, 'paid_amount', '0.00', 1),
  (99057, 9820, 'open_amount', '-59.50', 1),
  (99058, 9820, 'correction_of', '9818', 0),
  (99059, 9820, 'correction_note', 'Corrects: R-18', 1),
  (99060, 9821, 'paid_amount', '0.00', 1),
  (99061, 9821, 'open_amount', '-50.00', 1),
  (99062, 9822, 'credit_note', '1', 0),
  (99063, 9822, 'correction_note', 'Credit note', 1),
  (99064, 9822, 'paid_amount', '0.00', 1),
  (99065, 9822, 'open_amount', '-25.00', 1),
  (99066, 9823, 'paid_amount', '0.00', 1),
  (99067, 9823, 'open_amount', '60.00', 1),
  (99068, 9825, 'paid_amount', '100.00', 1),
  (99069, 9825, 'open_amount', '200.00', 1),
  (99070, 9826, 'paid_amount', '100.00', 1),
  (99071, 9826, 'open_amount', '200.00', 1),
  (99072, 9829, 'paid_amount', '119.00', 1),
  (99073, 9829, 'open_amount', '0.00', 1);
