-- Other limits: gaps of an hour, and records of 5 hours.
-- signs in
-- /en/contract?date=2026-01-01
-- /de/contract?date=2026-01-01
-- /en/contract?date=2025-01-01
-- /en/contract?date=2027-01-01
-- /en/contract?user=2&date=2026-01-01
INSERT INTO kimai2_configuration (name, value) VALUES ('working_time_calc.enabled', '1'), ('working_time_calc.gap_tolerance', '60'), ('working_time_calc.max_duration', '5');
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'timezone', 'Europe/Berlin' FROM kimai2_users ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'work_contract_type', 'day' FROM kimai2_users ON DUPLICATE KEY UPDATE value = VALUES(value);
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'work_monday', '28800' FROM kimai2_users ON DUPLICATE KEY UPDATE value = VALUES(value);
DELETE FROM kimai2_timesheet;
INSERT INTO kimai2_timesheet (`user`, activity_id, project_id, start_time, end_time, duration, rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`)
SELECT u.id, 1, 1, r.start, r.end, TIMESTAMPDIFF(SECOND, r.start, r.end) - r.pause, 0, 0, r.zone, 0, 1, 'work', r.start, DATE(r.start), r.pause FROM kimai2_users u, (
  SELECT '2026-02-02 08:00:00' AS start, '2026-02-02 10:00:00' AS end, 0 AS pause, 'Europe/Berlin' AS zone
  UNION SELECT '2026-02-02 09:00:00', '2026-02-02 11:00:00', 600, 'Europe/Berlin'
  UNION SELECT '2026-02-02 11:03:00', '2026-02-02 12:00:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-02-02 12:03:01', '2026-02-02 13:00:00', 0, 'Europe/Berlin'
  -- Over midnight, with the next record at the same time.
  UNION SELECT '2026-02-09 20:00:00', '2026-02-10 00:06:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-02-09 23:45:00', '2026-02-10 01:30:00', 300, 'Europe/Berlin'
  UNION SELECT '2026-02-10 09:00:00', '2026-02-10 10:00:00', 0, 'Europe/Berlin'
  -- All records of a day belong to the day before.
  UNION SELECT '2026-02-16 21:00:00', '2026-02-16 23:30:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-02-16 23:20:00', '2026-02-17 02:00:00', 0, 'Europe/Berlin'
  -- Many records without a gap: the span ends too long after midnight.
  UNION SELECT '2026-03-02 14:00:00', '2026-03-03 02:00:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-03-03 02:00:00', '2026-03-03 12:00:00', 1800, 'Europe/Berlin'
  UNION SELECT '2026-03-03 11:00:00', '2026-03-03 20:00:00', 900, 'Europe/Berlin'
  -- Longer than 16 hours.
  UNION SELECT '2026-03-09 02:00:00', '2026-03-09 18:00:01', 0, 'Europe/Berlin'
  UNION SELECT '2026-03-10 02:00:00', '2026-03-10 18:00:00', 0, 'Europe/Berlin'
  -- The break is longer than the time.
  UNION SELECT '2026-03-16 08:00:00', '2026-03-16 09:00:00', 7200, 'Europe/Berlin'
  -- The change to the summer time, another time zone, and the ends of the year.
  UNION SELECT '2026-03-28 22:00:00', '2026-03-29 03:00:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-04-06 20:00:00', '2026-04-06 23:00:00', 0, 'Asia/Tokyo'
  UNION SELECT '2025-12-31 21:00:00', '2026-01-01 03:00:00', 0, 'Europe/Berlin'
  UNION SELECT '2026-12-31 21:00:00', '2027-01-01 03:00:00', 0, 'Europe/Berlin') r;
