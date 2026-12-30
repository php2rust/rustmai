-- All customers of a search, with all values, also numbers that are texts.
-- /en/admin/customer/export
-- /de/admin/customer/export
-- /ja/admin/customer/export
-- /en/admin/customer/export?orderBy=number&order=DESC
-- /en/admin/customer/export?visibility=3&country=DE
-- /en/admin/customer/export?visibility=2
-- /en/admin/customer/export?searchTerm=nothing-has-this
-- /en/admin/customer/export?searchTerm=Tokyo&size=10&page=3
-- /en/admin/customer/export?visibility=nonsense&orderBy=nonsense&unknown=1
UPDATE kimai2_customers SET number = '0012', company = '1.50', phone = '+49 30 1234',
  fax = '1234567890123456', mobile = '123456789012345', comment = 'first line\r\nthe second line is longer',
  budget = 1234.5, time_budget = 360060, budget_type = 'month', color = '#ff0000', visible = 0,
  vat_id = '1e5', contact = '=1+1', email = 'info@example.com', homepage = 'https://example.com',
  city = '東京', postcode = '12345', address_line1 = '.5', address_line2 = '5.', address_line3 = '0',
  buyer_reference = 'added', address = '0.5' WHERE id = 1;
UPDATE kimai2_customers SET time_budget = 3599, budget = 1000000, billable = 0, company = '-',
  number = '1.2.3' WHERE id = 2;
