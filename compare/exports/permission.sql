-- The user role cannot export, and can see the rates.
-- /en/timesheet/export/csv
-- /en/timesheet/export/nothing
-- /en/timesheet/
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed)
  SELECT id, 'export_own_timesheet', 0 FROM kimai2_roles WHERE name = 'ROLE_USER';
