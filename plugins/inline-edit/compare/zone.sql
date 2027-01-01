INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES (911, 1, 1, 1, '2026-01-02 08:00:00', '2026-01-02 10:00:00', 7200, 'Of the boss', 0, 0, 'UTC', 0, 1, 'work', '2026-01-02', 0), (912, 1, 1, 1, '2026-01-03 08:00:00', '2026-01-03 10:00:00', 7200, 'Exported', 0, 1, 'UTC', 0, 1, 'work', '2026-01-03', 0);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND name = 'timezone';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'timezone', 'America/New_York');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'create_tag', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'edit_billable_own_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rules.allow_overlapping_records', '0') ON DUPLICATE KEY UPDATE value = '0';
