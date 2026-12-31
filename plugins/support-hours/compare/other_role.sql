-- A role that has only the right for the report.
-- /en/reporting/
-- /en/reporting/support-hours
-- /en/reporting/support-hours?month=2026-04
-- /en/reporting/support-hours/settings
INSERT INTO kimai2_roles (id, name) VALUES (901, 'ROLE_TEAMLEAD'), (902, 'ROLE_USER');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) VALUES (901, 'support_hours_report', 1), (901, 'view_reporting', 1), (902, 'support_hours_report', 1);
INSERT INTO kimai2_configuration (name, value) VALUES ('support_hours.customer_ids', '1');
