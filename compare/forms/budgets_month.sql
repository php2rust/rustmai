-- Budgets, which a record cannot exceed.
UPDATE kimai2_customers SET budget = 100000, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_projects SET time_budget = 216000, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_activities SET budget = 200 WHERE id = 2;
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT id, 'hourly_rate', '60' FROM kimai2_users WHERE username = 'worker';
INSERT INTO kimai2_configuration (name, value) VALUES
  ('timesheet.rules.allow_overbooking_budget', '0');
