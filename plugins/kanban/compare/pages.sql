-- The pages.
-- signs in
-- /kanban/
-- /kanban/project/1
-- /kanban/project/1/list
-- /kanban/project/2
-- /kanban/project/2/list
-- /kanban/project/99
-- /kanban/project/3
-- /kanban/project/3/list
-- /en/dashboard/

DELETE FROM kimai_kanban_boards;
INSERT INTO kimai_kanban_boards (id, project_id, activity_id, title, created_at) VALUES (901, 1, 1, 'Website <b>', '2026-01-01 10:00:00'), (902, 2, NULL, 'No activity', '2026-01-02 10:00:00');
INSERT INTO kimai_kanban_lists (id, board_id, title, position, color) VALUES (901, 901, 'To do & more', 0, NULL), (902, 901, 'Doing', 1, '#eb5a46'), (903, 901, 'Done', 2, '#F2D600'), (904, 902, 'Other', 0, 'wrong');
INSERT INTO kimai_kanban_tasks (id, list_id, created_by_id, active_timesheet_id, title, description, position, start_date, due_date, end_date, is_done, created_at) VALUES
  (901, 901, 2, NULL, 'First <i>task</i>', '# Text\n<b>', 0, '2026-01-02', '2026-02-03', '2026-03-04', 0, '2026-01-01 10:00:00'),
  (902, 901, NULL, NULL, 'Second', NULL, 1, NULL, NULL, NULL, 1, '2026-01-01 10:00:00'),
  (903, 901, 3, NULL, 'Third', '', 2, NULL, '2026-12-31', NULL, 0, '2026-01-01 10:00:00'),
  (904, 902, 2, NULL, 'Fourth', NULL, 0, NULL, NULL, NULL, 0, '2026-01-01 10:00:00'),
  (905, 904, 2, NULL, 'Of another board', NULL, 0, NULL, NULL, NULL, 0, '2026-01-01 10:00:00');
INSERT INTO kimai_kanban_task_timesheets (task_id, timesheet_id) VALUES (901, 101), (901, 130), (901, 115), (901, 181), (902, 187), (905, 199);
INSERT INTO kimai_kanban_checklist_items (id, task_id, text, is_checked, position, parent_id) VALUES (901, 901, 'One & <b>', 1, 0, NULL), (902, 901, 'Two', 0, 1, NULL), (903, 901, 'Below one', 1, 0, 901), (904, 901, 'Below one, 2', 0, 1, 901), (905, 902, 'Ready', 1, 0, NULL);
INSERT INTO kimai_kanban_task_attachments (id, task_id, uploaded_by_id, filename, original_name, mime_type, size, created_at) VALUES (901, 901, 2, 'gone.png', 'Ångström \\ \"a\".png', 'image/png', 1234, '2026-01-01 10:00:00'), (902, 901, NULL, 'gone2.png', 'b.png', 'image/png', 99, '2026-01-02 10:00:00');
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'create_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'edit_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'delete_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'create_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'edit_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'delete_kanban', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD';
DELETE FROM kimai2_user_preferences WHERE user_id IN (1, 3) AND name IN ('language', 'locale');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (1, 'language', 'pt_BR'), (1, 'locale', 'pt_BR'), (3, 'language', 'de'), (3, 'locale', 'de');
