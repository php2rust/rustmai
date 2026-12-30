-- Numbers that two projects can have, and new projects for the teams of the user.
INSERT INTO kimai2_configuration (name, value) VALUES ('project.number_format', 'P{M}{D}-{pc+10,4}'),
  ('project.rules.allow_duplicate_number', '1'), ('project.copy_teams_on_create', '1');
UPDATE kimai2_projects SET number = '0007' WHERE id = 2;
UPDATE kimai2_projects SET number = CONCAT('P', DATE_FORMAT(UTC_TIMESTAMP(), '%m%d'), '-0014') WHERE id = 3;
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233'), (2, 'B', NULL), (3, 'C', NULL);
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead)
SELECT u.id, t.id, u.username = 'lead' FROM kimai2_users u, kimai2_teams t WHERE u.username IN ('boss', 'lead') AND t.id < 3;
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_SUPER_ADMIN'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT id, IF(name = 'ROLE_TEAMLEAD', 'create_project', 'budget_project'), name = 'ROLE_TEAMLEAD' FROM kimai2_roles
WHERE name IN ('ROLE_SUPER_ADMIN', 'ROLE_TEAMLEAD');
