-- The mode `default`.
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.recalculate.mode', 'default');
UPDATE kimai2_timesheet SET hourly_rate = 11, internal_rate = 5 WHERE id = 1;
SET @worker = (SELECT id FROM kimai2_users WHERE username = 'worker');
SET @lead = (SELECT id FROM kimai2_users WHERE username = 'lead');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES
  (@worker, 'hourly_rate', '60'), (@worker, 'internal_rate', '41.5'), (@lead, 'hourly_rate', '100');
INSERT INTO kimai2_customers_rates (user_id, customer_id, rate, fixed, internal_rate) VALUES (NULL, 1, 70, 0, 50), (@lead, 2, 5000, 1, NULL);
INSERT INTO kimai2_projects_rates (user_id, project_id, rate, fixed, internal_rate) VALUES (@worker, 1, 85.25, 0, NULL);
INSERT INTO kimai2_activities_rates (user_id, activity_id, rate, fixed, internal_rate) VALUES (NULL, 2, 250, 1, 100);
