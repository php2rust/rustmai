-- More combinations than the form shows, and all records.
-- signs in
-- /en/timesheet/create
-- /en/timesheet/

INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (920, 1, 'Project 0', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (921, 1, 'Project 1', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (922, 1, 'Project 2', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (923, 1, 'Project 3', 0, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (924, 1, 'Project 4', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (925, 1, 'Project 5', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (926, 1, 'Project 6', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (927, 1, 'Project 7', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (928, 1, 'Project 8', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (929, 1, 'Project 9', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (930, 1, 'Project 10', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (931, 1, 'Project 11', 1, 0, 0, 1, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities) VALUES (932, 1, 'Project 12', 1, 0, 0, 1, 1);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES
  (950, 2, 1, 920, '2026-12-01 01:00:00', '2026-12-01 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-01 01:00:00', '2026-12-01 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-01', 0),
  (954, 2, 1, 921, '2026-12-02 01:00:00', '2026-12-02 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-02 01:00:00', '2026-12-02 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-02', 0),
  (955, 2, 1, 921, '2026-12-02 02:00:00', '2026-12-02 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-02 02:00:00', '2026-12-02 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-02', 0),
  (958, 2, 1, 922, '2026-12-03 01:00:00', '2026-12-03 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-03 01:00:00', '2026-12-03 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-03', 0),
  (959, 2, 1, 922, '2026-12-03 02:00:00', '2026-12-03 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-03 02:00:00', '2026-12-03 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-03', 0),
  (960, 2, 1, 922, '2026-12-03 03:00:00', '2026-12-03 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-03 03:00:00', '2026-12-03 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-03', 0),
  (962, 2, 1, 923, '2026-12-04 01:00:00', '2026-12-04 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-04 01:00:00', '2026-12-04 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-04', 0),
  (963, 2, 1, 923, '2026-12-04 02:00:00', '2026-12-04 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-04 02:00:00', '2026-12-04 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-04', 0),
  (964, 2, 1, 923, '2026-12-04 03:00:00', '2026-12-04 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-04 03:00:00', '2026-12-04 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-04', 0),
  (965, 2, 1, 923, '2026-12-04 04:00:00', '2026-12-04 04:30:00', TIMESTAMPDIFF(SECOND, '2026-12-04 04:00:00', '2026-12-04 04:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-04', 0),
  (966, 2, 1, 924, '2026-12-05 01:00:00', '2026-12-05 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-05 01:00:00', '2026-12-05 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-05', 0),
  (970, 2, 1, 925, '2026-12-06 01:00:00', '2026-12-06 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-06 01:00:00', '2026-12-06 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-06', 0),
  (971, 2, 1, 925, '2026-12-06 02:00:00', '2026-12-06 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-06 02:00:00', '2026-12-06 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-06', 0),
  (974, 2, 1, 926, '2026-12-07 01:00:00', '2026-12-07 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-07 01:00:00', '2026-12-07 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-07', 0),
  (975, 2, 1, 926, '2026-12-07 02:00:00', '2026-12-07 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-07 02:00:00', '2026-12-07 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-07', 0),
  (976, 2, 1, 926, '2026-12-07 03:00:00', '2026-12-07 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-07 03:00:00', '2026-12-07 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-07', 0),
  (978, 2, 1, 927, '2026-12-08 01:00:00', '2026-12-08 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-08 01:00:00', '2026-12-08 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-08', 0),
  (979, 2, 1, 927, '2026-12-08 02:00:00', '2026-12-08 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-08 02:00:00', '2026-12-08 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-08', 0),
  (980, 2, 1, 927, '2026-12-08 03:00:00', '2026-12-08 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-08 03:00:00', '2026-12-08 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-08', 0),
  (981, 2, 1, 927, '2026-12-08 04:00:00', '2026-12-08 04:30:00', TIMESTAMPDIFF(SECOND, '2026-12-08 04:00:00', '2026-12-08 04:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-08', 0),
  (982, 2, 1, 928, '2026-12-09 01:00:00', '2026-12-09 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-09 01:00:00', '2026-12-09 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-09', 0),
  (986, 2, 1, 929, '2026-12-10 01:00:00', '2026-12-10 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-10 01:00:00', '2026-12-10 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-10', 0),
  (987, 2, 1, 929, '2026-12-10 02:00:00', '2026-12-10 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-10 02:00:00', '2026-12-10 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-10', 0),
  (990, 2, 1, 930, '2026-12-11 01:00:00', '2026-12-11 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-11 01:00:00', '2026-12-11 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-11', 0),
  (991, 2, 1, 930, '2026-12-11 02:00:00', '2026-12-11 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-11 02:00:00', '2026-12-11 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-11', 0),
  (992, 2, 1, 930, '2026-12-11 03:00:00', '2026-12-11 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-11 03:00:00', '2026-12-11 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-11', 0),
  (994, 2, 1, 931, '2026-12-12 01:00:00', '2026-12-12 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-12 01:00:00', '2026-12-12 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-12', 0),
  (995, 2, 1, 931, '2026-12-12 02:00:00', '2026-12-12 02:30:00', TIMESTAMPDIFF(SECOND, '2026-12-12 02:00:00', '2026-12-12 02:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-12', 0),
  (996, 2, 1, 931, '2026-12-12 03:00:00', '2026-12-12 03:30:00', TIMESTAMPDIFF(SECOND, '2026-12-12 03:00:00', '2026-12-12 03:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-12', 0),
  (997, 2, 1, 931, '2026-12-12 04:00:00', '2026-12-12 04:30:00', TIMESTAMPDIFF(SECOND, '2026-12-12 04:00:00', '2026-12-12 04:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-12', 0),
  (998, 2, 1, 932, '2026-12-13 01:00:00', '2026-12-13 01:30:00', TIMESTAMPDIFF(SECOND, '2026-12-13 01:00:00', '2026-12-13 01:30:00'), 'x', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-13', 0);
INSERT INTO kimai2_configuration (name, value) VALUES ('quick_entry.recent_activity_weeks', '0');
