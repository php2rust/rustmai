-- Test data for the timesheet pages. Use it only in an empty test database
-- with the users of signed_in.py: @worker and @lead are their ids.
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');

INSERT INTO kimai2_customers (id, name, number, visible, country, currency, timezone, color, time_budget, budget, billable, language, created_at) VALUES
  (1, 'Ångström & Söhne', '0001', 1, 'DE', 'EUR', 'Europe/Berlin', '#009688', 0, 0, 1, 'de', '2026-01-05 08:00:00'),
  (2, 'Tokyo <Trading>', '0002', 1, 'JP', 'JPY', 'Asia/Tokyo', NULL, 0, 0, 1, 'ja', '2026-01-05 08:00:00'),
  (3, 'Hidden Ltd', '0003', 0, 'GB', 'GBP', 'Europe/London', NULL, 0, 0, 0, 'en', '2026-01-05 08:00:00');
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, color, time_budget, billable, global_activities, created_at) VALUES
  (1, 1, 'Website', 1, 0, '#FF5722', 0, 1, 1, '2026-01-05 08:00:00'),
  (2, 2, '東京 Office', 1, 0, NULL, 0, 1, 0, '2026-01-05 08:00:00'),
  (3, 3, 'Old project', 0, 0, NULL, 0, 0, 1, '2026-01-05 08:00:00');
INSERT INTO kimai2_activities (id, project_id, name, visible, color, time_budget, budget, billable, created_at) VALUES
  (1, NULL, 'Programming', 1, '#2196F3', 0, 0, 1, '2026-01-05 08:00:00'),
  (2, 1, 'Design', 1, NULL, 0, 0, 1, '2026-01-05 08:00:00'),
  (3, 2, 'Meeting', 1, NULL, 0, 0, 0, '2026-01-05 08:00:00');
INSERT INTO kimai2_tags (id, name, color, visible) VALUES
  (1, 'urgent', '#b60205', 1),
  (2, 'remote', NULL, 1);
INSERT INTO kimai2_timesheet (id, `user`, activity_id, project_id, start_time, end_time, duration, description, rate, fixed_rate, hourly_rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (1, @worker, 1, 1, '2026-03-02 08:00:00', '2026-03-02 10:30:00', 9000, 'First line\nSecond line', 125, NULL, 50, 0, 'UTC', 125, 1, 'work', '2026-03-02 10:30:00', '2026-03-02', 0),
  (2, @worker, 2, 1, '2026-03-02 10:00:00', '2026-03-02 12:00:00', 7200, NULL, 100, NULL, 50, 1, 'UTC', 80, 1, 'work', '2026-03-02 12:00:00', '2026-03-02', 0),
  (3, @worker, 3, 2, '2026-03-03 07:15:00', '2026-03-03 08:00:00', 1800, '<b>not bold</b> & "quoted"', 9000, 9000, NULL, 0, 'UTC', 9000, 0, 'work', '2026-03-03 08:00:00', '2026-03-03', 900),
  (4, @worker, 1, 3, '2026-03-04 22:00:00', '2026-03-05 01:00:00', 10800, 'over midnight', 0, NULL, 0, 0, 'UTC', 0, 0, 'work', '2026-03-05 01:00:00', '2026-03-04', 0),
  (5, @lead, 1, 1, '2026-03-05 09:00:00', '2026-03-05 17:00:00', 25200, 'lead', 700, NULL, 100, 0, 'UTC', 420, 1, 'work', '2026-03-05 17:00:00', '2026-03-05', 3600);
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) VALUES (1, 1), (1, 2), (3, 2);
