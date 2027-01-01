-- The list with open and billed records, and its filters.
-- signs in
-- /en/abrechnung
-- /de/abrechnung
-- /en/abrechnung?state=billed
-- /en/abrechnung?state=all
-- /de/abrechnung?state=all&performSearch=1
-- /en/abrechnung?state=nope
-- /en/abrechnung?period=2026-04
-- /de/abrechnung?period=2026-04&state=all
-- /en/abrechnung?period=2026
-- /en/abrechnung?period=2027&performSearch=1
-- /en/abrechnung?period=2025
-- /en/abrechnung?period=2025-12
-- /en/abrechnung?period=1970
-- /en/abrechnung?period=1970-01
-- /en/abrechnung?period=2999-12
-- /en/abrechnung?period=1969
-- /en/abrechnung?period=2026-13
-- /en/abrechnung?period=nope
-- /en/abrechnung?period[]=2026
-- /en/abrechnung?customers[]=1
-- /en/abrechnung?customers[]=2&users[]=2&state=all
-- /en/abrechnung?customers[]=1&customers[]=2&state=all
-- /en/abrechnung?customers[]=999
-- /en/abrechnung?users[]=3
-- /en/abrechnung?users[]=1&users[]=2&orderBy=user&order=DESC
-- /en/abrechnung?orderBy=user
-- /en/abrechnung?orderBy=duration&order=DESC
-- /en/abrechnung?orderBy=rate&period=2026-03
-- /en/abrechnung?orderBy=description&order=DESC
-- /en/abrechnung?orderBy=nope&order=nope
-- /en/abrechnung?searchTerm=line
-- /en/abrechnung?searchTerm=nothing+like+this
-- /de/abrechnung?searchTerm=%3Cb%3E&state=billed
-- /en/abrechnung?searchTerm=line&customers[]=1&period=2026-04&state=all&orderBy=duration&order=DESC&performSearch=1
-- /en/abrechnung?page=2
-- /en/abrechnung?year=2026&month=4
-- /en/abrechnung?year=2026&month=4&customer=1&user=2
-- /en/abrechnung?year=2026
-- /en/abrechnung?year=12&month=13&customer=0&user=x
-- /en/abrechnung?customer=%201%20&user=2.5
-- /en/abrechnung?month=5
-- /en/abrechnung?year[]=2026
-- /en/abrechnung?year=2026&customer[]=1
-- /en/abrechnung?removeDefaultQuery=x&_token=wrong
-- /en/abrechnung/csv
-- /de/abrechnung/csv
-- /en/abrechnung/csv?state=all&period=2026-04
-- /en/abrechnung/csv?state=billed&period=2026
-- /en/abrechnung/csv?customers[]=999
-- /en/abrechnung/csv?setDefaultQuery=x&_token=wrong
-- /en/abrechnung/mark
-- /en/abrechnung/undo/0123456789abcdef0123456789abcdef
-- /en/admin/system-config/edit/abrechnung
-- /en/admin/system-config/
-- /en/dashboard/
UPDATE kimai2_timesheet SET exported = (id % 4 = 0);
UPDATE kimai2_timesheet SET rate = 0, hourly_rate = 0 WHERE id % 13 = 0;
UPDATE kimai2_timesheet SET rate = 0, duration = 0, end_time = start_time WHERE id % 29 = 0 AND end_time IS NOT NULL;
UPDATE kimai2_timesheet SET billable = 0 WHERE id % 11 = 0;
UPDATE kimai2_timesheet SET description = NULL WHERE id % 7 = 0;
UPDATE kimai2_timesheet SET description = '<b>bold</b> & more' WHERE id % 9 = 0;
UPDATE kimai2_customers SET currency = ELT(id, 'EUR', 'JPY', 'USD');
UPDATE kimai2_customers SET name = '=1+1 "Söhne"' WHERE id = 2;
