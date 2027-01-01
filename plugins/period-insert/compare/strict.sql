UPDATE kimai2_projects SET budget = 1000, time_budget = 72000, budget_type = 'month', start = '2026-03-04', end = '2026-04-07', global_activities = 1 WHERE id = 2;
UPDATE kimai2_activities SET visible = 0 WHERE id = 3;
REPLACE INTO kimai2_user_preferences (user_id, name, value) VALUES (3, 'work_contract_type', 'day'), (3, 'work_monday', '28800'), (3, 'work_tuesday', '27000'), (3, 'work_friday', '3600');
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'period_insert', 1 FROM kimai2_roles WHERE name IN ('ROLE_USER', 'ROLE_TEAMLEAD');
UPDATE kimai2_activities SET budget = 100, time_budget = 3600 WHERE id = 2;
UPDATE kimai2_customers SET budget = 300 WHERE id = 1;
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rules.allow_future_times', '0'), ('timesheet.rules.allow_overlapping_records', '0'), ('timesheet.rules.allow_overbooking_budget', '0'), ('timesheet.rules.allow_zero_duration', '0'), ('timesheet.rules.break_time_active', '1'), ('timesheet.rules.require_activity', '1');
