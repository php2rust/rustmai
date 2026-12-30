-- Users in teams, with a supervisor and preferences.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 1, 0), (3, 1, 1), (3, 2, 0);
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, title, avatar, roles, last_login, auth, account, color, supervisor_id)
VALUES (10, 'ended', 'ended@example.test', 'x', 'Gone & <b>', 0, '2026-01-01 00:00:00', 'Title', NULL, '[]', NULL, 'kimai', '55', '#ff0000', 3);
UPDATE kimai2_users SET supervisor_id = 3, account = 'A-1' WHERE id = 2;
DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND name IN ('hourly_rate', 'own_field');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'hourly_rate', '45.5'), (2, 'own_field', 'mine'), (2, '__internal', 'x');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'view_user' AS name UNION SELECT 'view_other_profile' UNION SELECT 'edit_other_profile' UNION SELECT 'preferences_other_profile'
) p WHERE r.name = 'ROLE_TEAMLEAD';
