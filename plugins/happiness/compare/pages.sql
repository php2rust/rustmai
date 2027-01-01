-- The reports and the hours of the projects.
-- signs in
-- /en/reporting/active-projects
-- /en/reporting/active-projects?week=2026-W13
-- /en/reporting/active-projects?week=2026-W12
-- /en/reporting/active-projects?week=2026-W53
-- /en/reporting/active-projects?week=2026-W54
-- /en/reporting/active-projects?week=2026-W00
-- /en/reporting/active-projects?week=x
-- /en/reporting/active-projects?week[]=1
-- /en/reporting/active-projects?week=0001-W01
-- /en/reporting/active-projects?week=9999-W52
-- /en/reporting/active-projects?week=2025-W01
-- /en/reporting/active-projects?week=2026-W49
-- /sv/reporting/active-projects?week=2026-W13
-- /en/reporting/
-- /en/reporting/active-projects/901/spent?week=2026-W03
-- /en/reporting/active-projects/901/spent?week=2026-W10
-- /en/reporting/active-projects/901/spent?week=2025-W20
-- /en/reporting/active-projects/902/spent?week=2026-W13
-- /en/reporting/active-projects/903/spent?week=2026-W13
-- /en/reporting/active-projects/907/spent?week=2026-W13
-- /en/reporting/active-projects/904/spent?week=2026-W50
-- /en/reporting/active-projects/1/spent?week=2026-W13
-- /en/reporting/active-projects/99999/spent?week=2026-W13
-- /en/reporting/active-projects/906/spent?week=x
-- /sv/reporting/active-projects/901/spent?week=2026-W13
-- /en/admin/retainer-balance
-- /sv/admin/retainer-balance
-- /en/admin/retainer-balance/901
-- /de/admin/retainer-balance/901
-- /en/admin/retainer-balance/903
-- /en/admin/retainer-balance/904
-- /en/admin/retainer-balance/907
-- /en/admin/retainer-balance/908
-- /en/admin/retainer-balance/1
-- /en/admin/retainer-balance/99999

INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_USER'), ('ROLE_TEAMLEAD');
INSERT INTO kimai2_roles_permissions (role_id, permission, allowed) SELECT id, 'view_reporting', 1 FROM kimai2_roles WHERE name = 'ROLE_TEAMLEAD' ON DUPLICATE KEY UPDATE allowed = 1;
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone) VALUES
  (901, '12', 1, 'SE', 'SEK', 'Europe/Stockholm'),
  (902, 'Zoo', 0, 'SE', 'SEK', 'Europe/Stockholm');
INSERT INTO kimai2_projects (id, customer_id, name, visible, budget, time_budget, billable, global_activities, end) VALUES
  (901, 1, 'Retainer', 1, 0, 0, 1, 1, NULL),
  (902, 1, 'Fixed price', 1, 100, 36000, 1, 1, NULL),
  (903, 901, 'Retainer without a start', 1, 0, 7200, 1, 1, NULL),
  (904, 902, 'Of a hidden customer', 1, 0, 0, 1, 1, NULL),
  (905, 901, 'Ended', 1, 0, 7200, 1, 1, '2026-01-01'),
  (906, 2, 'Small <budget>', 1, 0, 60, 1, 0, '2099-01-01'),
  (907, 901, 'Later', 1, 0, 0, 1, 1, NULL),
  (908, 901, 'No longer a retainer', 1, 0, 0, 1, 1, NULL);
INSERT INTO kimai2_projects_meta (project_id, name, value, visible) VALUES
  (901, 'happiness_retainer', '1', 1),
  (901, 'happiness_retainer_hours', '10.5', 1),
  (901, 'happiness_retainer_start', '2026-01', 1),
  (901, 'happiness_retainer_text', 'Saldo {closing}\n{month}: {hours} {logged} {opening} {adjustment}', 1),
  (903, 'happiness_retainer', 'yes', 1),
  (903, 'happiness_retainer_hours', 'x', 1),
  (904, 'happiness_retainer', ' TRUE ', 1),
  (904, 'happiness_retainer_start', ' 2026-11 ', 1),
  (907, 'happiness_retainer', 'on', 1),
  (907, 'happiness_retainer_hours', '2', 1),
  (907, 'happiness_retainer_start', '2099-01', 1),
  (908, 'happiness_retainer', '0', 1),
  (908, 'happiness_retainer_start', '2026-13', 1);
INSERT INTO kimai2_activities (id, project_id, name, visible, budget, time_budget, billable) VALUES
  (901, NULL, 'FAKTURERAS ej', 1, 0, 0, 1),
  (902, NULL, 'Hidden', 0, 0, 0, 1);
INSERT INTO kimai2_happiness_retainer_adjustments (project_id, month, hours) VALUES
  (901, '2026-03', -4.25), (901, '2026-05', 0), (901, '2025-01', 7), (904, '2026-12', 3);
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES
  (901, 2, 1, 901, '2026-01-05 08:00:00', '2026-01-05 10:15:00', TIMESTAMPDIFF(SECOND, '2026-01-05 08:00:00', '2026-01-05 10:15:00'), 'First', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-05', 0),
  (902, 3, 1, 901, '2026-01-31 23:30:00', '2026-02-01 00:30:00', TIMESTAMPDIFF(SECOND, '2026-01-31 23:30:00', '2026-02-01 00:30:00'), 'Next month in Tokyo', 10.5, 0, 'Asia/Tokyo', 3.25, 1, 'work', '2026-02-01', 0),
  (903, 2, 901, 901, '2026-01-06 08:00:00', '2026-01-06 18:00:00', TIMESTAMPDIFF(SECOND, '2026-01-06 08:00:00', '2026-01-06 18:00:00'), 'Does not count', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-06', 0),
  (904, 2, 1, 901, '2026-03-05 08:00:00', '2026-03-05 22:00:00', TIMESTAMPDIFF(SECOND, '2026-03-05 08:00:00', '2026-03-05 22:00:00'), 'Too much', 10.5, 0, 'UTC', 3.25, 0, 'work', '2026-03-05', 0),
  (905, 2, 1, 901, '2025-12-31 08:00:00', '2025-12-31 10:00:00', TIMESTAMPDIFF(SECOND, '2025-12-31 08:00:00', '2025-12-31 10:00:00'), 'Before the start', 10.5, 0, 'UTC', 3.25, 1, 'work', '2025-12-31', 0),
  (906, 1, 1, 901, '2026-04-06 08:00:00', NULL, NULL, 'Runs', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-04-06', 0),
  (907, 1, 1, 902, '2026-03-23 08:00:00', '2026-03-23 12:00:01', TIMESTAMPDIFF(SECOND, '2026-03-23 08:00:00', '2026-03-23 12:00:01'), 'Week
of <b>March</b>', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-23', 0),
  (908, 2, 1, 902, '2026-03-24 08:00:00', '2026-03-24 20:00:00', TIMESTAMPDIFF(SECOND, '2026-03-24 08:00:00', '2026-03-24 20:00:00'), NULL, 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-24', 0),
  (909, 3, 1, 902, '2026-01-10 08:00:00', '2026-01-10 09:00:00', TIMESTAMPDIFF(SECOND, '2026-01-10 08:00:00', '2026-01-10 09:00:00'), 'Long ago', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-01-10', 0),
  (910, 2, 1, 906, '2026-03-24 08:00:30', '2026-03-24 08:02:00', TIMESTAMPDIFF(SECOND, '2026-03-24 08:00:30', '2026-03-24 08:02:00'), 'Over the budget', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-24', 0),
  (911, 2, 902, 1, '2026-03-25 08:00:00', '2026-03-25 09:07:00', TIMESTAMPDIFF(SECOND, '2026-03-25 08:00:00', '2026-03-25 09:07:00'), 'Hidden activity', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-25', 0),
  (912, 2, 1, 904, '2026-12-01 08:00:00', '2026-12-01 09:00:00', TIMESTAMPDIFF(SECOND, '2026-12-01 08:00:00', '2026-12-01 09:00:00'), 'Of a hidden customer', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-12-01', 0),
  (913, 1, 1, 907, '2026-03-29 23:59:59', '2026-03-30 01:00:00', TIMESTAMPDIFF(SECOND, '2026-03-29 23:59:59', '2026-03-30 01:00:00'), 'On Sunday', 10.5, 0, 'UTC', 3.25, 1, 'work', '2026-03-29', 0),
  (914, 2, 1, 908, '2026-03-26 08:00:00', '2026-03-26 09:00:00', TIMESTAMPDIFF(SECOND, '2026-03-26 08:00:00', '2026-03-26 09:00:00'), 'Not billable', 10.5, 0, 'UTC', 3.25, 0, 'work', '2026-03-26', 0);
