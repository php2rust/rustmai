-- Comments and rates of projects, and a team lead who can change them.
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
SET @boss = (SELECT id FROM kimai2_users WHERE username = 'boss');
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (@worker, 1, 0), (@lead, 1, 1);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (1, 1);
INSERT INTO kimai2_projects_comments (id, project_id, created_by_id, message, created_at, pinned) VALUES
  (1, 1, @boss, 'First <b>comment</b>\r\nline', '2026-03-28 23:30:00', 0), (2, 1, @lead, 'Second', '2026-03-29 03:30:00', 1),
  (3, 2, @worker, 'Another project', '2026-07-01 12:00:00', 0);
INSERT INTO kimai2_projects_rates (id, user_id, project_id, rate, fixed, internal_rate) VALUES
  (1, NULL, 1, 80.5, 0, 40.255), (2, @lead, 1, 100, 1, NULL), (3, NULL, 2, 5000, 0, NULL);
UPDATE kimai2_users SET alias = 'Zoé "the lead"', account = 'A-1', title = 'Head' WHERE username = 'lead';
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'edit_teamlead_project', 1 FROM kimai2_roles
WHERE name = 'ROLE_TEAMLEAD';
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_team_project', 1 FROM kimai2_roles
WHERE name = 'ROLE_USER';
