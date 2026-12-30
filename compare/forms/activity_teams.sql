-- The teams that an activity has, and the permissions of a lead.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'Büro', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' FROM kimai2_users u, kimai2_teams t
WHERE u.username IN ('worker', 'lead') AND t.id = 1 OR u.username = 'boss' AND t.id = 2;
INSERT INTO kimai2_activities_teams (activity_id, team_id) VALUES (1, 1);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 1 FROM kimai2_roles r, (
  SELECT 'create_team' AS name UNION SELECT 'permissions_teamlead_activity' UNION SELECT 'view_team_activity'
  UNION SELECT 'details_team_activity'
) p WHERE r.name = 'ROLE_TEAMLEAD';
