-- The page of a customer, with budgets, projects, comments and rates.
-- /en/admin/customer/1/details
-- /en/admin/customer/2/details
-- /en/admin/customer/3/details
-- /en/admin/customer/99/details
-- /de/admin/customer/1/details
-- /ja/admin/customer/1/details
-- /ar/admin/customer/2/details
-- /en/admin/customer/1/projects/1
-- /en/admin/customer/1/projects/2
-- /en/admin/customer/1/projects/9
-- /en/admin/customer/1/projects/0
-- /en/admin/customer/3/projects/1
-- /en/admin/customer/99/projects/1
UPDATE kimai2_customers SET number = '0001', comment = 'First line\r\nSecond <b>line</b>', company = 'Söhne & GmbH',
  vat_id = 'DE123', contact = 'Contact "One"', address_line1 = 'Street 1', postcode = '10115', city = 'Berlin',
  phone = '+49 1', fax = '+49 2', mobile = '+49 3', email = 'one@example.com', homepage = 'https://example.com/?a=1&b=2',
  invoice_email = 'invoice@example.com', budget = 1234.567, time_budget = 360000, language = 'de_CH',
  timezone = 'America/New_York' WHERE id = 1;
UPDATE kimai2_customers SET address = 'Old street 1\r\n12345 Town', budget = 100000, budget_type = 'month', time_budget = 90
  WHERE id = 2;
INSERT INTO kimai2_customers_meta (customer_id, name, value, visible) VALUES (1, 'color', 'dark red', 1), (1, 'hidden', 'x', 0);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, color, time_budget, billable, global_activities, created_at,
  comment, order_number, number, start, end, timezone, budget_type)
SELECT 100 + seq, 1, CONCAT(ELT(1 + seq % 3, 'Project ', 'Änderung ', 'project '), LPAD(seq, 2, '0')), seq % 4 <> 0,
  (seq % 3) * 500.25, IF(seq % 2, '#ff8800', NULL), (seq % 4) * 7200, seq % 5 <> 0, 1, '2026-01-05 08:00:00',
  ELT(1 + seq % 3, NULL, 'A <i>note</i>\nmore', ''), IF(seq % 2, CONCAT('O', seq), NULL), CONCAT('P-', seq),
  IF(seq % 3 = 1, '2026-01-31 23:00:00', NULL), IF(seq % 3 < 2, '2026-02-27 23:00:00', NULL), 'Europe/Berlin',
  IF(seq % 4 = 1, 'month', NULL)
FROM seq_1_to_12;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, hourly_rate, exported,
  timezone, internal_rate, billable, category, date_tz, `break`)
SELECT u.id, 1, p.id, UTC_TIMESTAMP(), UTC_TIMESTAMP(), 3600 + p.id, 40.555, 40, 0, 'UTC', 20.125, p.id % 2, 'work', UTC_DATE(), 0
FROM kimai2_users u, kimai2_projects p WHERE u.username IN ('worker', 'boss') AND p.id < 108;
INSERT INTO kimai2_customers_comments (customer_id, created_by_id, message, created_at, pinned)
SELECT 1, u.id, m.text, '2026-03-28 23:30:00' + INTERVAL m.id * 5 + u.id HOUR, m.id = 2 FROM kimai2_users u, (
  SELECT 1 AS id, 'Short' AS text UNION SELECT 2, 'Two\r\nlines <b>x</b> https://example.com/a?b=1&c=2'
  UNION SELECT 3, 'My name: {{user.timezone}}, {{user.hourly_rate}}/{{user.internal_rate}}/{{user.nope}} *star*' UNION SELECT 4, '0'
) m;
INSERT INTO kimai2_customers_rates (user_id, customer_id, rate, fixed, internal_rate)
SELECT id, 1, id * 10.555, id % 2, IF(id = 3, NULL, id * 5) FROM kimai2_users WHERE username <> 'admin';
INSERT INTO kimai2_customers_rates (user_id, customer_id, rate, fixed, internal_rate) VALUES (NULL, 1, 0, 1, 0), (NULL, 2, 70, 0, NULL);
UPDATE kimai2_users SET alias = 'Bob "the lead"' WHERE username = 'lead';
