-- The lists with the script and the style.
-- signs in
-- /en/timesheet/
-- /de/timesheet/page/2
-- /en/timesheet/?searchTerm=x
-- /en/team/timesheet/
-- /en/team/timesheet/page/2
-- /en/about
-- /en/calendar/

INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate, exported, timezone, internal_rate, billable, category, date_tz, `break`) VALUES (911, 1, 1, 1, '2026-01-02 08:00:00', '2026-01-02 10:00:00', 7200, 'Of the boss', 0, 0, 'UTC', 0, 1, 'work', '2026-01-02', 0), (912, 1, 1, 1, '2026-01-03 08:00:00', '2026-01-03 10:00:00', 7200, 'Exported', 0, 1, 'UTC', 0, 1, 'work', '2026-01-03', 0);
INSERT IGNORE INTO kimai2_roles (name) VALUES ('ROLE_TEAMLEAD');
