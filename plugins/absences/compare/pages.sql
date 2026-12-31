-- All pages of the plugin with the working times and the dashboard.
-- signs in
-- /en/absences
-- /es/absences?year=2025
-- /en/absences?year=2026
-- /en/absences?year=1999
-- /en/absences?year=x
-- /en/absences?year[]=2026
-- /en/absences?year=2027
-- /de/absences?year=2026
-- /en/absences/team
-- /es/absences/team?month=2026-03&year=2026
-- /en/absences/team?month=2026-03&user=2
-- /en/absences/team?month=2026-04&user=2&year=2026
-- /en/absences/team?user=904&month=2024-02
-- /en/absences/team?user=905&month=2026-01
-- /en/absences/team?month=2026-13
-- /en/absences/team?month=x&user=999
-- /en/absences/team?month=2026-3
-- /ar/absences/team?month=2026-03
-- /ja/absences/team?month=2026-05
-- /en/absences/holidays
-- /en/absences/holidays?year=2026&copy=1
-- /es/absences/holidays?year=2026&copy=1
-- /en/absences/holidays?year=2025
-- /en/absences/holidays?year=2025&copy=1
-- /en/absences/holidays?year=2026&copy=2
-- /en/absences/holidays?year=2000&copy=1
-- /en/absences/entitlements
-- /es/absences/entitlements
-- /en/reporting/
-- /en/reporting/absences
-- /es/reporting/absences?year=2026
-- /en/reporting/absences?year=2025
-- /en/reporting/absences?from=2026-03-23&to=2026-03-25
-- /en/reporting/absences?from=2026-03-25&to=2026-03-23&year=2025
-- /en/reporting/absences?from=2026-02-31&to=2026-03-25
-- /en/reporting/absences?from=x&to=2026-03-25
-- /en/reporting/absences?from=2026-03-01
-- /en/reporting/absences?year=2026&users[]=2&users[]=905&users[]=3
-- /en/reporting/absences?year=2026&users=2
-- /en/reporting/absences?year=2026&users[]=x&users[]=1
-- /en/reporting/absences?year=2026&types[]=vacation&types[]=nope
-- /en/reporting/absences?year=2026&types[]=study&users[]=905
-- /en/reporting/absences?year=2024
-- /en/reporting/absences/export
-- /es/reporting/absences/export?year=2026
-- /en/reporting/absences/export?from=2026-03-23&to=2026-03-25&types[]=sickness&users[]=2
-- /en/reporting/absences/export?year=2024
-- /en/dashboard/
-- /es/dashboard/
-- /en/contract?date=2026-06-01
-- /es/contract?date=2025-06-01
-- /en/contract?date=2026-06-01&user=2
-- /en/contract?date=2027-01-01
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (901, 'zoe', 'zoe@example.com', 'x', 'Zoë <b>', 1, '2026-01-05 23:30:00', '["ROLE_ADMIN"]', 'kimai', 0),
  (902, 'api', 'api@example.com', 'x', NULL, 1, NULL, '[]', 'kimai', 1),
  (903, 'gone', 'gone@example.com', 'x', 'Gone 100%', 0, NULL, '[]', 'kimai', 0),
  (904, 'small', 'small@example.com', 'x', 'an "alias", with a comma', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (905, 'new', 'new@example.com', 'x', 'New', 1, NULL, '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (901, 'A'), (902, 'B');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 901, 0), (3, 901, 1), (902, 901, 0), (903, 901, 0), (904, 901, 0), (3, 902, 0), (905, 902, 1);
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR name = 'holidays';
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, d.name, d.value FROM kimai2_users u, (
  SELECT 'work_contract_type' AS name, 'day' AS value UNION SELECT 'work_monday', '28800' UNION SELECT 'work_tuesday', '27000' UNION SELECT 'work_wednesday', '28800' UNION SELECT 'work_thursday', '28800' UNION SELECT 'work_friday', '14430') d
WHERE u.id <> 905;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (904, 'timezone', 'America/New_York'), (904, 'language', 'es'), (1, 'holidays', '25'), (2, 'holidays', '3.5'), (3, 'holidays', '0'), (904, 'holidays', '1');
DELETE FROM kimai2_absences;
DELETE FROM kimai2_absences_holidays;
INSERT INTO kimai2_absences_holidays (id, date, name, half_day, created_at) VALUES
  (901, '2025-01-01', 'New Year', 0, NOW()), (902, '2025-05-01', 'Labour <b>Day</b>', 0, NOW()), (903, '2025-12-24', 'Christmas "Eve"', 1, NOW()),
  (904, '2024-02-29', 'Leap', 1, NOW()), (905, '2026-01-01', 'New Year', 0, NOW()), (906, '2026-03-24', 'Half & half', 1, NOW()),
  (907, '2026-04-03', 'Good Friday', 0, NOW()), (908, '2026-12-31', 'Old Year', 1, NOW()), (909, '2027-01-01', 'New Year', 0, NOW()), (910, '2026-05-03', 'A Sunday', 0, NOW());
INSERT INTO kimai2_absences (id, user_id, date, type, full_day, hours, comment, source, created_by_id, created_at, updated_at) VALUES
  (901, 2, '2026-03-23', 'vacation', 1, NULL, NULL, 'manual', 1, NOW(), NOW()), (902, 2, '2026-03-24', 'vacation', 1, NULL, 'Beach <i>x</i>', 'manual', 1, NOW(), NOW()),
  (903, 2, '2026-03-25', 'sickness', 0, 2.50, 'Dentist, "late"', 'import', NULL, NOW(), NOW()), (904, 2, '2026-03-25', 'study', 0, 7.00, NULL, 'manual', NULL, NOW(), NOW()),
  (905, 2, '2026-03-26', 'vacation', 1, NULL, '', 'manual', NULL, NOW(), NOW()), (906, 2, '2026-03-26', 'other', 0, 1.25, NULL, 'manual', NULL, NOW(), NOW()),
  (907, 2, '2026-03-28', 'sickness', 0, 3.00, 'A Saturday', 'manual', NULL, NOW(), NOW()), (908, 2, '2026-12-24', 'vacation', 0, 4.00, NULL, 'manual', NULL, NOW(), NOW()),
  (909, 2, '2025-08-05', 'vacation', 1, NULL, NULL, 'manual', NULL, NOW(), NOW()), (910, 3, '2026-03-24', 'sickness', 1, NULL, NULL, 'manual', NULL, NOW(), NOW()),
  (911, 1, '2026-03-02', 'vacation', 1, NULL, NULL, 'manual', NULL, NOW(), NOW()), (912, 1, '2026-12-31', 'vacation', 1, NULL, 'Last day', 'manual', NULL, NOW(), NOW()),
  (913, 904, '2026-03-02', 'vacation', 1, NULL, 'Uno', 'manual', NULL, NOW(), NOW()), (914, 904, '2026-03-03', 'vacation', 1, NULL, 'Dos', 'manual', NULL, NOW(), NOW()),
  (915, 905, '2026-03-04', 'vacation', 1, NULL, 'No contract', 'manual', NULL, NOW(), NOW()), (916, 903, '2026-03-04', 'study', 1, NULL, NULL, 'manual', NULL, NOW(), NOW()),
  (917, 2, '2026-04-03', 'other', 1, NULL, 'On a holiday', 'manual', NULL, NOW(), NOW()), (918, 2, '2026-04-06', 'odd', 1, NULL, 'Unknown', 'manual', NULL, NOW(), NOW());
