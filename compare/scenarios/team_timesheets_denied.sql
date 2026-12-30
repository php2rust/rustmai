-- A role for each permission of the times of other users, breaks, a tracking
-- mode without times, and a default search.
-- /en/team/timesheet/
-- /en/team/timesheet/create
-- /en/team/timesheet/create_mu
-- /en/team/timesheet/5/edit
-- /en/team/timesheet/1/edit
-- /en/team/timesheet/5/duplicate
-- /en/team/timesheet/1/duplicate
-- /en/timesheet/
-- /en/timesheet/5/edit
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, p.allowed FROM kimai2_roles r, (
  SELECT 'ROLE_USER' AS role, 'view_other_timesheet' AS name, 1 AS allowed UNION SELECT 'ROLE_USER', 'create_other_timesheet', 1
  UNION SELECT 'ROLE_TEAMLEAD', 'edit_other_timesheet', 0 UNION SELECT 'ROLE_TEAMLEAD', 'create_other_timesheet', 0
  UNION SELECT 'ROLE_TEAMLEAD', 'export_other_timesheet', 0 UNION SELECT 'ROLE_TEAMLEAD', 'view_rate_other_timesheet', 1
) p WHERE r.name = p.role;
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.mode', 'punch'), ('timesheet.rules.break_time_active', '1');
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'search-default', 'TeamTimesListing', '{"searchTerm":"","users":["2"],"teams":[],"size":"25","order":"ASC","orderBy":"user"}'
FROM kimai2_users WHERE username IN ('lead', 'boss');
