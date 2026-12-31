INSERT INTO kimai2_personal_tasks (id, user_id, project_id, activity_id, title, description, status, priority, due_date, estimated_minutes, created_at, updated_at) VALUES
  (901, 2, 1, 1, 'A <b>task</b>', 'Two\nlines', 'todo', 'high', '2020-01-01', 90, '2026-03-01 10:00:00', '2026-03-01 10:00:00'),
  (902, 2, NULL, NULL, 'In the backlog', NULL, 'backlog', 'low', NULL, NULL, '2026-03-02 10:00:00', '2026-03-01 10:00:00'),
  (903, 1, NULL, 2, 'Other user', '', 'backlog', 'normal', NULL, 0, '2026-03-03 10:00:00', '2026-03-01 10:00:00');
