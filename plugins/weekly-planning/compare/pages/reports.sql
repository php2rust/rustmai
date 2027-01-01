-- The assignments and the deviations.
-- signs in
-- /en/weekly-planning/assignments
-- /en/weekly-planning/assignments?week=2026-06-01&view=person
-- /en/weekly-planning/assignments?week=2026-06-01&view=customer
-- /en/weekly-planning/assignments?week=2026-06-01&view=project
-- /en/weekly-planning/assignments?week=2026-06-01&view=detail
-- /en/weekly-planning/assignments?week=2026-06-01&view=x
-- /en/weekly-planning/assignments?view=project
-- /en/weekly-planning/assignments?view=detail
-- /en/weekly-planning/assignments?view=customer
-- /en/weekly-planning/assignments?week=2026-06-10&view=project
-- /en/weekly-planning/assignments?week=2026-08-10
-- /es/weekly-planning/assignments?view=project
-- /en/weekly-planning/assignments?week=x
-- /en/weekly-planning/assignments/export
-- /en/weekly-planning/assignments/export?week=2026-06-01
-- /es/weekly-planning/assignments/export?week=2026-06-10
-- /en/weekly-planning/assignments/export?week=2026-08-10
-- /en/weekly-planning/deviations
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10
-- /en/weekly-planning/deviations?from=2026-06-10&to=2026-06-01&view=status
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&view=person
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&view=customer
-- /en/weekly-planning/deviations?from=2026-06-01&view=x
-- /en/weekly-planning/deviations?from=2026-01-01&to=2026-12-31
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&user=2
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&user=0&status=matched
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&customer=1&view=person
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&status=unplanned
-- /en/weekly-planning/deviations?from=2026-06-01&to=2026-06-10&status=x
-- /en/weekly-planning/deviations?to=2026-06-10
-- /en/weekly-planning/deviations?from=2026-09-01
-- /es/weekly-planning/deviations?view=status
-- /de/weekly-planning/deviations?from=2026-06-01&to=2026-06-10
-- /en/weekly-planning/deviations?user[]=1
-- /en/weekly-planning/deviations/export
-- /en/weekly-planning/deviations/export?from=2026-06-01&to=2026-06-10
-- /es/weekly-planning/deviations/export?from=2026-06-01&to=2026-06-10&user=2
-- /en/weekly-planning/deviations/export?from=2026-09-01
DELETE FROM kimai2_weekly_planning_periods;
INSERT INTO kimai2_users (id, username, email, password, alias, enabled, registration_date, roles, auth, system_account) VALUES
  (901, 'zoë.w', 'zoe@example.com', 'x', 'Zoë "W" <b>, Ärger & Söhne', 1, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (902, 'gone', 'gone@example.com', 'x', '', 0, '2026-01-05 23:30:00', '[]', 'kimai', 0);
INSERT INTO kimai2_teams (id, name) VALUES (901, 'Ä <team>'), (902, 'Second'), (903, 'Not led');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 901, 0), (3, 901, 1), (901, 902, 0), (3, 902, 1), (902, 902, 0), (3, 903, 0), (1, 903, 1);
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, color, budget_type) VALUES
  (901, 1, 'Budget', 1, 0, 720000, NULL, NULL), (902, 1, 'budget small', 1, 0, 36000, NULL, NULL), (903, 2, 'Monthly', 1, 0, 360000, NULL, 'month'),
  (904, 1, 'Of another team', 1, 0, 7200000, NULL, NULL), (905, 1, 'Of the team', 1, 0, 3600000, NULL, NULL), (906, 2, 'Hidden', 0, 0, 36000, NULL, NULL), (907, 2, 'No time', 1, 0, 0, NULL, NULL), (908, 2, 'Idle', 1, 0, 90000, NULL, NULL);
INSERT INTO kimai2_projects_teams (project_id, team_id) VALUES (904, 903), (905, 901);
DELETE FROM kimai2_user_preferences WHERE name LIKE 'work\_%' OR name = 'holidays';
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, d.name, d.value FROM kimai2_users u, (
  SELECT 'work_contract_type' AS name, 'day' AS value UNION SELECT 'work_monday', '28800' UNION SELECT 'work_tuesday', '27000' UNION SELECT 'work_wednesday', '28800' UNION SELECT 'work_thursday', '28800' UNION SELECT 'work_friday', '14400') d
WHERE u.id < 901;
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'work_start_day', '2026-03-03'), (901, 'work_monday', '36000'), (901, 'work_sunday', '3600');
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, fixed_rate, hourly_rate, exported, timezone, internal_rate, billable, category, modified_at, date_tz, `break`) VALUES
  (901, 2, 1, 901, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), '09:00:00'), 18000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), 0),
  (902, 2, 1, 901, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -14 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -14 DAY), '09:00:00'), 36000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -14 DAY), 0),
  (903, 3, 1, 902, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -20 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -20 DAY), '09:00:00'), 39000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -20 DAY), 0),
  (904, 2, 1, 903, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -8 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -8 DAY), '09:00:00'), 7200, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -8 DAY), 0),
  (905, 2, 1, 1, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), '09:00:00'), 5400, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -7 DAY), 0),
  (906, 2, 1, 904, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -6 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -6 DAY), '09:00:00'), 3600, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL -6 DAY), 0),
  (907, 2, 1, 901, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '09:00:00'), 12345, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 0),
  (908, 2, 1, 907, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '09:00:00'), 1800, NULL, 0, NULL, 0, 0, 'UTC', 0, 0, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 0),
  (909, 2, 1, 2, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '09:00:00'), 7200, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 0),
  (910, 1, 1, 901, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '09:00:00'), 3600, NULL, 0, NULL, 0, 0, 'UTC', 0, 0, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 0),
  (911, 901, 1, 905, ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '08:00:00'), ADDTIME(DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), '09:00:00'), 9000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 0),
  (912, 2, 1, 901, ADDTIME(DATE('2026-06-02'), '08:00:00'), ADDTIME(DATE('2026-06-02'), '09:00:00'), 36000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-02'), 0),
  (913, 2, 1, 902, ADDTIME(DATE('2026-06-03'), '08:00:00'), ADDTIME(DATE('2026-06-03'), '09:00:00'), 7200, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-03'), 0),
  (914, 901, 1, 1, ADDTIME(DATE('2026-06-07'), '08:00:00'), ADDTIME(DATE('2026-06-07'), '09:00:00'), 3600, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-07'), 0),
  (915, 902, 1, 901, ADDTIME(DATE('2026-06-08'), '08:00:00'), ADDTIME(DATE('2026-06-08'), '09:00:00'), 3600, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-08'), 0),
  (916, 3, 1, 901, ADDTIME(DATE('2026-06-08'), '08:00:00'), ADDTIME(DATE('2026-06-08'), '09:00:00'), 5000, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-08'), 0),
  (917, 1, 1, 907, ADDTIME(DATE('2026-06-10'), '08:00:00'), ADDTIME(DATE('2026-06-10'), '09:00:00'), 7200, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-10'), 0),
  (918, 2, 1, 906, ADDTIME(DATE('2026-06-10'), '08:00:00'), ADDTIME(DATE('2026-06-10'), '09:00:00'), 7200, NULL, 0, NULL, 0, 0, 'UTC', 0, 1, 'work', NULL, DATE('2026-06-10'), 0);
INSERT INTO kimai2_weekly_planning_periods (id, week_start, status, created_at) VALUES (901, DATE_ADD(DATE_SUB(CURDATE(), INTERVAL WEEKDAY(CURDATE()) DAY), INTERVAL 0 DAY), 'draft', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (901, 901, 2, 38.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (901, 901, 901, 10, 'Note <b>\nsecond', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (902, 901, 902, 2.5, NULL, 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (903, 901, 903, 2, ' ', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (904, 901, 907, 0.5, '', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (902, 901, 1, 20, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (905, 902, 901, 1, NULL, 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (906, 902, 906, 3, 'hidden', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (903, 901, 901, 11, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (907, 903, 905, 30, 'too many', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (904, 901, 902, 8, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (908, 904, 901, 8, 'of a user who is gone', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (905, 901, 3, 36.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_periods (id, week_start, status, created_at) VALUES (902, '2026-06-01', 'published', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (906, 902, 2, 38.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (909, 906, 901, 10, 'June', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (910, 906, 902, 2, NULL, 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (911, 906, 1, 4, 'x', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (907, 902, 901, 0, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (912, 907, 1, 2, 'no capacity', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (908, 902, 1, 36.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (913, 908, 904, 40, 'Other team; "q", ä', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_periods (id, week_start, status, created_at) VALUES (903, '2026-06-08', 'closed', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (909, 903, 2, 38.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (914, 909, 901, 5, 'Closed', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (910, 903, 3, 36.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (915, 910, 901, 1.39, NULL, 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (911, 903, 902, 1.25, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (916, 911, 906, 1.25, '-', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_periods (id, week_start, status, created_at) VALUES (904, '2026-07-06', 'draft', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (912, 904, 2, 38.5, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (917, 912, 906, 3, 'only hidden', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_plans (id, period_id, user_id, capacity_hours, created_at, updated_at) VALUES (913, 904, 1, 10, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (918, 913, 2, 3, 'again', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
INSERT INTO kimai2_weekly_planning_allocations (id, plan_id, project_id, hours, notes, created_by_id, updated_by_id, created_at, updated_at) VALUES (919, 913, 906, 3, 'h', 1, 1, '2026-01-02 03:04:05', '2026-01-02 03:04:05');
