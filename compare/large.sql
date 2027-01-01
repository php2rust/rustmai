-- The data of a company that has used the program for three years: 200 users
-- in 40 teams, 500 customers, 2000 projects, 6000 activities and 400000
-- records. Each value comes from the number of its row, so two databases get
-- the same data. For MariaDB, after `compare/serve.sh` made the test users.
-- The pages that `compare/large.py` compares:
-- /en/dashboard/
-- /en/timesheet/
-- /en/timesheet/page/3?size=100
-- /en/team/timesheet/
-- /en/team/timesheet/page/2000?size=50
-- /en/team/timesheet/?searchTerm=Ticket&size=50
-- /en/team/timesheet/?daterange=6/1/2026+-+6/30/2026&size=100
-- /en/team/timesheet/?customers[]=1014&size=50
-- /en/team/timesheet/?tags[]=1005&size=50
-- /en/team/timesheet/?orderBy=duration&order=ASC&size=50
-- /en/admin/customer/
-- /en/admin/customer/page/4?searchTerm=Acme
-- /en/admin/customer/1014/details
-- /en/admin/project/
-- /en/admin/project/page/12?orderBy=customer
-- /en/admin/project/1001/details
-- /en/admin/activity/
-- /en/admin/activity/page/40
-- /en/admin/activity/1051/details
-- /en/admin/teams/
-- /en/admin/tags/
-- /en/admin/user/
-- /en/admin/user/page/2?orderBy=username
-- /en/calendar/
-- /en/reporting/user/month?date=2026-05-10&user=1005
-- /en/reporting/user/year?date=2026-05-10&user=1005
-- /en/reporting/users/week?date=2026-05-10
-- /en/reporting/users/month?date=2026-05-10
-- /en/reporting/users/year?date=2026-05-10
-- /en/reporting/project_view
-- /en/reporting/project_details?project=1001
-- /en/reporting/project_daterange?month=2026-05-10
-- /en/reporting/project_inactive
-- /en/reporting/customer/monthly_projects/view?date=2026-05-10
-- /en/export/?daterange=6/1/2026+-+6/30/2026
-- /en/invoice/?daterange=6/1/2026+-+6/30/2026&customers[]=1014
-- /en/invoice/show
-- /en/profile/user5
-- /api/timesheets?user=all&size=100
-- /api/timesheets?user=all&size=500&full=true
-- /api/projects
-- /api/activities
-- /api/customers
-- /api/users
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, title, roles, auth, totp_enabled, system_account, supervisor_id)
  SELECT 1000 + seq, CONCAT('user', seq), CONCAT('user', seq, '@example.test'), (SELECT password FROM kimai2_users WHERE username = 'worker'),
    ELT(1 + MOD(seq, 5), 'Zoë Müller', 'Łukasz Nowak', '山田 太郎', 'O''Brien', NULL), MOD(seq, 17) <> 0, '2023-01-02 08:00:00',
    ELT(1 + MOD(seq, 3), 'Developer', NULL, 'Designer'), IF(MOD(seq, 20) = 0, '["ROLE_TEAMLEAD"]', IF(seq = 7, '["ROLE_ADMIN"]', '[]')),
    'kimai', 0, 0, IF(MOD(seq, 3) = 0, 3, NULL)
  FROM seq_1_to_200;
INSERT INTO kimai2_user_preferences (user_id, name, value)
  SELECT 1000 + seq, 'timezone', ELT(1 + MOD(seq, 4), 'Europe/Berlin', 'America/New_York', 'Asia/Tokyo', 'UTC') FROM seq_1_to_200
  UNION ALL SELECT 1000 + seq, 'language', ELT(1 + MOD(seq, 3), 'de', 'en', 'fr') FROM seq_1_to_200
  UNION ALL SELECT 1000 + seq, 'hourly_rate', 40 + MOD(seq, 60) FROM seq_1_to_200;
INSERT INTO kimai2_teams (id, name, color)
  SELECT 1000 + seq, CONCAT('Team ', LPAD(seq, 3, '0')), ELT(1 + MOD(seq, 3), '#ff0000', '#00aa00', NULL) FROM seq_1_to_40;
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
  SELECT 1000 + seq, 1001 + MOD(seq, 40), MOD(seq, 20) = 0 FROM seq_1_to_200
  UNION ALL SELECT 1000 + seq, 1001 + MOD(seq * 7 + 3, 40), 0 FROM seq_1_to_200 WHERE MOD(seq * 7 + 3, 40) <> MOD(seq, 40)
  UNION ALL SELECT 3, 1000 + seq, 1 FROM seq_1_to_10;
INSERT INTO kimai2_customers (id, name, number, comment, visible, company, country, currency, timezone, budget, time_budget, budget_type, billable, created_at, language)
  SELECT 1000 + seq, CONCAT(ELT(1 + MOD(seq, 6), 'Acme', 'Öko & Söhne', 'Żuraw', '東京商事', 'L''Atelier', 'Nord <AG>'), ' ', seq), CONCAT('C', LPAD(seq, 5, '0')),
    IF(MOD(seq, 4) = 0, 'A *good* customer', NULL), MOD(seq, 11) <> 0, IF(MOD(seq, 2) = 0, CONCAT('Company ', seq), NULL),
    ELT(1 + MOD(seq, 4), 'DE', 'US', 'JP', 'FR'), ELT(1 + MOD(seq, 4), 'EUR', 'USD', 'JPY', 'EUR'), ELT(1 + MOD(seq, 4), 'Europe/Berlin', 'America/New_York', 'Asia/Tokyo', 'Europe/Paris'),
    IF(MOD(seq, 5) = 0, 100000, 0), IF(MOD(seq, 7) = 0, 3600000, 0), IF(MOD(seq, 10) = 0, 'month', NULL), 1, '2023-01-02 08:00:00', 'en'
  FROM seq_1_to_500;
INSERT INTO kimai2_projects (id, customer_id, name, order_number, comment, visible, budget, time_budget, budget_type, start, end, timezone, billable, global_activities, number, created_at)
  SELECT 1000 + seq, 1001 + MOD(seq * 13, 500), CONCAT(ELT(1 + MOD(seq, 5), 'Website', 'Büro', 'Support', '会計', 'Migration'), ' ', seq), IF(MOD(seq, 3) = 0, CONCAT('PO-', seq), NULL),
    IF(MOD(seq, 6) = 0, 'With a comment', NULL), MOD(seq, 13) <> 0, IF(MOD(seq, 4) = 0, 50000, 0), IF(MOD(seq, 5) = 0, 720000, 0), IF(MOD(seq, 20) = 0, 'month', NULL),
    IF(MOD(seq, 8) = 0, '2023-01-01 00:00:00', NULL), IF(MOD(seq, 16) = 0, '2025-12-31 23:59:59', NULL), 'UTC', MOD(seq, 9) <> 0, MOD(seq, 10) <> 0, CONCAT('P', seq), '2023-01-02 08:00:00'
  FROM seq_1_to_2000;
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, billable, number, created_at)
  SELECT 1000 + seq, IF(seq <= 50, NULL, 1001 + MOD(seq, 2000)), CONCAT(ELT(1 + MOD(seq, 6), 'Design', 'Übersetzung', 'Programming', '会議', 'Testing', 'Support'), ' ', seq),
    MOD(seq, 19) <> 0, IF(MOD(seq, 12) = 0, 10000, 0), 0, 1, NULL, '2023-01-02 08:00:00'
  FROM seq_1_to_6000;
INSERT INTO kimai2_customers_teams (customer_id, team_id) SELECT 1000 + seq, 1001 + MOD(seq, 40) FROM seq_1_to_500 WHERE MOD(seq, 3) <> 0;
INSERT INTO kimai2_projects_teams (project_id, team_id) SELECT 1000 + seq, 1001 + MOD(seq * 13, 40) FROM seq_1_to_2000 WHERE MOD(seq, 4) = 1;
INSERT INTO kimai2_customers_rates (customer_id, user_id, rate, fixed) SELECT 1000 + seq, IF(MOD(seq, 2) = 0, 1000 + MOD(seq, 200) + 1, NULL), 50 + MOD(seq, 100), 0 FROM seq_1_to_300;
INSERT INTO kimai2_tags (id, name, color, visible) SELECT 1000 + seq, CONCAT('tag ', LPAD(seq, 4, '0')), IF(MOD(seq, 3) = 0, '#336699', NULL), 1 FROM seq_1_to_600;
-- 200 users have about 1.8 records a day from 1 January 2024 to 31 December
-- 2026. Those of a team work in the same twelve activities for a month.
CREATE TEMPORARY TABLE large_records AS
  SELECT seq AS n, 1001 + MOD(seq, 200) AS user, MOD(MOD(seq, 40) * 149 + FLOOR(seq / 11112) * 31 + MOD(CRC32(CONCAT('a', seq)), 12) * 7, 5950) AS pick,
    TIMESTAMP('2024-01-01 00:00:00') + INTERVAL FLOOR(seq / 365) DAY + INTERVAL 420 + MOD(CRC32(CONCAT('t', seq)), 600) MINUTE AS begin,
    60 * (5 + MOD(CRC32(CONCAT('d', seq)), 400)) AS duration, 40 + MOD(seq, 60) AS hourly
  FROM seq_1_to_400000;
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, hourly_rate, internal_rate, exported, timezone, billable, category, modified_at, date_tz, break)
  SELECT 10000 + n, r.user, 1051 + pick, a.project_id, begin, begin + INTERVAL duration SECOND, duration,
    ELT(1 + MOD(n, 5), NULL, 'Call with the customer', 'Fehler behoben & getestet', '会議の準備', CONCAT('Ticket #', n, '\n- first\n- second')),
    ROUND(duration / 3600 * hourly, 4), hourly, ROUND(duration / 3600 * hourly, 4), begin < '2026-10-01', 'UTC', MOD(n, 9) <> 0, 'work', begin + INTERVAL duration SECOND, DATE(begin), 0
  FROM large_records r INNER JOIN kimai2_activities a ON a.id = 1051 + pick;
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) SELECT 10000 + seq, 1001 + MOD(CRC32(seq), 600) FROM seq_1_to_400000 WHERE MOD(seq, 6) = 0;
INSERT INTO kimai2_invoices (customer_id, user_id, invoice_number, created_at, timezone, total, tax, currency, status, due_days, vat, invoice_filename)
  SELECT 1001 + MOD(seq, 500), 1, CONCAT('2026/', LPAD(seq, 5, '0')), TIMESTAMP('2024-01-15 10:00:00') + INTERVAL seq * 5 HOUR, 'UTC', 100 + MOD(seq * 37, 9000), MOD(seq * 7, 900), 'EUR',
    ELT(1 + MOD(seq, 4), 'new', 'pending', 'paid', 'canceled'), 30, 19, CONCAT('2026_', LPAD(seq, 5, '0'))
  FROM seq_1_to_5000;
ANALYZE TABLE kimai2_timesheet, kimai2_projects, kimai2_activities, kimai2_customers, kimai2_users;
