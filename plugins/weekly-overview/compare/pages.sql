-- The page with breaks, a week without a time, and hours for some days.
-- signs in
-- /en/admin/weekly-overview/
-- /de/admin/weekly-overview/
-- /ja/admin/weekly-overview/
-- /en/admin/weekly-overview
UPDATE kimai2_activities SET name = 'Pause' WHERE id = 3;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'work_monday', '28800'), (2, 'work_wednesday', '3600') ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (2, 1, 1, '2026-04-06 08:00:00', '2026-04-06 08:00:00', 0, 0, 0, 'UTC', 0, 1, 'work', '2026-04-06 08:00:00', '2026-04-06', 0),
  (2, 1, 1, '2026-04-15 08:00:00', '2026-04-15 09:30:15', 5415, 0, 0, 'Asia/Tokyo', 0, 1, 'work', '2026-04-15 08:00:00', '2026-04-15', 600),
  (2, 1, 1, '2027-01-02 08:00:00', NULL, NULL, 0, 0, 'UTC', 0, 1, 'work', '2027-01-02 08:00:00', '2027-01-02', 0);
