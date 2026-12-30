-- The user role sees the rates, and the users have other settings.
-- /en/timesheet/export/csv
-- /en/timesheet/export/xlsx
-- /en/timesheet/export/print
-- /de/timesheet/export/print?daterange=1.3.2026+-+31.3.2026
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT id, 'view_rate_own_timesheet', 1 FROM kimai2_roles WHERE name = 'ROLE_USER';
INSERT INTO kimai2_user_preferences (user_id, name, value)
  SELECT id, 'timezone', 'Asia/Tokyo' FROM kimai2_users WHERE username = 'worker';
INSERT INTO kimai2_user_preferences (user_id, name, value)
  SELECT id, 'locale', 'de' FROM kimai2_users WHERE username = 'worker';
