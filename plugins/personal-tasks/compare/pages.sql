-- Tasks of all kinds for two users.
-- signs in
-- /personal-tasks
-- /personal-tasks?status=todo
-- /personal-tasks?status=done&project=1
-- /personal-tasks?status=unknown
-- /personal-tasks?status=&project=2
-- /personal-tasks?project=0
-- /personal-tasks?project=99999
-- /personal-tasks/create
-- /personal-tasks/create?status=done
-- /personal-tasks/create?status=x
-- /personal-tasks/901/edit
-- /personal-tasks/903/edit
-- /personal-tasks/99999/edit
-- /personal-tasks/x/edit
-- /en/
INSERT INTO kimai2_personal_tasks (id, user_id, project_id, activity_id, title, description, status, priority, due_date, estimated_minutes, created_at, updated_at) VALUES
  (901, 2, 1, 1, 'A <b>task</b>', 'Two\nlines', 'todo', 'high', '2020-01-01', 90, '2026-03-01 10:00:00', '2026-03-01 10:00:00'),
  (902, 2, 2, NULL, 'Done', NULL, 'done', 'low', '2020-01-01', 60, '2026-03-02 10:00:00', '2026-03-01 10:00:00'),
  (903, 1, NULL, 2, 'Other user', '', 'backlog', 'normal', NULL, 0, '2026-03-03 10:00:00', '2026-03-01 10:00:00'),
  (904, 2, 3, 3, 'Without a date', '', 'in_progress', 'nonsense', NULL, NULL, '2026-03-04 10:00:00', '2026-03-01 10:00:00'),
  (905, 2, NULL, NULL, 'Without a project', '', 'nonsense', 'normal', '2040-01-01', 45, '2026-03-05 10:00:00', '2026-03-01 10:00:00'),
  (906, 2, NULL, NULL, 'Newer', '', 'todo', 'normal', '2020-01-01', 1, '2026-03-06 10:00:00', '2026-03-01 10:00:00');
