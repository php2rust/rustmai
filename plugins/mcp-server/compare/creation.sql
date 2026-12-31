INSERT INTO kimai2_customers (id, name, number, comment, visible, country, currency, timezone) VALUES
  (901, 'Acme', '9001', NULL, 1, 'DE', 'EUR', 'Europe/Berlin'), (902, 'ACME', '9002', NULL, 1, 'DE', 'EUR', 'Europe/Berlin'),
  (903, 'Acme Ltd', NULL, 'secret', 1, 'DE', 'EUR', 'Europe/Berlin'), (904, '!Urgent: Client', '', 'acme', 1, 'DE', 'EUR', 'Europe/Berlin'),
  (905, 'Team only', '9005', NULL, 1, 'DE', 'EUR', 'Europe/Berlin');
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone)
SELECT 910 + seq, CONCAT('Bulk ', seq), 1, 'DE', 'EUR', 'Europe/Berlin' FROM seq_1_to_12;
INSERT INTO kimai2_projects (id, customer_id, name, number, order_number, comment, visible) VALUES
  (901, 901, 'Shop', 'P1', 'secret-1', NULL, 1), (902, 902, 'Shop', NULL, NULL, 'secret', 1), (903, 901, 'Archive', NULL, NULL, NULL, 0),
  (904, 904, '!Urgent work: now', NULL, NULL, 'Acme', 1), (905, 905, 'Of a team', NULL, NULL, NULL, 1);
INSERT INTO kimai2_activities (id, project_id, name, number, comment, visible) VALUES
  (901, 1, 'Old work', 'A1', NULL, 0), (902, NULL, 'Acme support', NULL, 'secret', 1), (903, 901, 'Programming', NULL, NULL, 1),
  (904, NULL, '!Urgent: Client', NULL, NULL, 1);
INSERT INTO kimai2_teams (id, name) VALUES (901, 'One');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (3, 901, 1);
INSERT INTO kimai2_customers_teams (customer_id, team_id) VALUES (905, 901);
