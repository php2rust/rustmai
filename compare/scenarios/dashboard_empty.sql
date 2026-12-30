-- A dashboard without a box, one with a box that is not allowed, and no permission.
-- /en/dashboard/
-- /en/dashboard/edit/
-- /en/widgets/working-time/2026/12
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'dashboard', 'default', IF(username = 'boss', '[]', '[{"id":"AmountToday","options":[]},{"id":"userDurationWeek","options":[]}]') FROM kimai2_users;
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
SELECT r.id, p.name, 0 FROM kimai2_roles r, (
  SELECT 'view_own_timesheet' AS name UNION SELECT 'view_user'
) p WHERE r.name = 'ROLE_USER'
ON DUPLICATE KEY UPDATE allowed = 0;
