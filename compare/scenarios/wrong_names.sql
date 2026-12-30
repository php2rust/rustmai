-- A search for records whose names break the rules of the forms.
-- /en/timesheet/?customers[]=2
-- /en/timesheet/?customers[]=1&customers[]=2
-- /en/timesheet/?projects[]=1&projects[]=2
-- /en/timesheet/?activities[]=1&activities[]=2
-- /en/timesheet/?tags[]=1&tags[]=2
-- /en/timesheet/export/csv?customers[]=1&customers[]=2
UPDATE kimai2_customers SET name = 'A "customer" <1> = x' WHERE id = 1;
UPDATE kimai2_projects SET name = '<Project> = 1' WHERE id = 1;
UPDATE kimai2_activities SET name = '<Activity> "1"' WHERE id = 1;
UPDATE kimai2_tags SET name = '<tag>' WHERE id = 1;
