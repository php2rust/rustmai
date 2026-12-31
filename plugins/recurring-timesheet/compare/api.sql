-- One series of two records, one record with a wrong interval.
-- An exported record cannot be changed.
UPDATE kimai2_timesheet SET exported = 0 WHERE id = 2;
UPDATE kimai2_timesheet SET end_time = start_time + INTERVAL 1 HOUR WHERE end_time IS NULL;
DELETE FROM kimai2_timesheet_meta;
INSERT INTO kimai2_timesheet_meta (timesheet_id, name, value, visible) VALUES
  (2, 'recurring', '1', 1),
  (2, 'recurring_interval', '2 week', 0),
  (2, 'recurring_series', '00000000-0000-1000-8000-000000000001', 0),
  (2, 'recurring_description', '{month} {year}', 0),
  (3, 'recurring', '1', 1),
  (3, 'recurring_interval', '40 week', 0),
  (3, 'recurring_series', '00000000-0000-1000-8000-000000000002', 0);
