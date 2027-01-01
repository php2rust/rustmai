-- The pages of the film time sheets.
-- signs in
-- /en/drehzettel/
-- /de/drehzettel/
-- /fr/drehzettel/
-- /en/drehzettel/engagement/new
-- /de/drehzettel/engagement/new
-- /en/drehzettel/engagement/901/edit
-- /en/drehzettel/engagement/902/edit
-- /de/drehzettel/engagement/903/edit
-- /en/drehzettel/engagement/904/edit
-- /en/drehzettel/engagement/99999/edit
-- /en/drehzettel/engagement/901/rules
-- /de/drehzettel/engagement/902/rules
-- /en/drehzettel/engagement/904/rules
-- /en/drehzettel/engagement/99999/rules
-- /en/drehzettel/engagement/902/delete
-- /en/drehzettel/engagement/99999/delete
-- /en/drehzettel/901/week
-- /en/drehzettel/901/week/2026
-- /en/drehzettel/901/week/2026/5
-- /en/drehzettel/901/week/2026/6
-- /de/drehzettel/901/week/2026/6
-- /en/drehzettel/901/week/2026/7
-- /de/drehzettel/901/week/2026/7
-- /fr/drehzettel/901/week/2026/8
-- /en/drehzettel/901/week/2026/9
-- /en/drehzettel/901/week/2026/10
-- /en/drehzettel/901/week/2026/13
-- /en/drehzettel/901/week/2026/14
-- /en/drehzettel/901/week/2026/19
-- /en/drehzettel/901/week/2026/53
-- /en/drehzettel/901/week/2026/54
-- /en/drehzettel/901/week/2026/0
-- /en/drehzettel/901/week/2025/1
-- /en/drehzettel/902/week/2026/6
-- /en/drehzettel/902/week/2026/15
-- /de/drehzettel/903/week/2026/2
-- /en/drehzettel/903/week/2026/4
-- /en/drehzettel/903/week/2026/6
-- /en/drehzettel/904/week/2026/6
-- /de/drehzettel/904/week/2026/6
-- /en/drehzettel/905/week/2026/6
-- /en/drehzettel/99999/week/2026/6
-- /en/drehzettel/901/month
-- /en/drehzettel/901/month/2026/2
-- /en/drehzettel/901/month/2026/02
-- /de/drehzettel/901/month/2026/2
-- /fr/drehzettel/901/month/2026/3
-- /en/drehzettel/901/month/2026/13
-- /en/drehzettel/901/month/2025/12
-- /en/drehzettel/902/month/2026/2
-- /en/drehzettel/903/month/2026/1
-- /en/drehzettel/904/month/2026/2
-- /en/drehzettel/99999/month/2026/2
-- /en/drehzettel/906/week/2026/6
-- /de/drehzettel/906/month/2026/2
-- /en/drehzettel/906/week/2026/7
-- /en/drehzettel/906/pdf/2026/6
-- /en/drehzettel/901/week/2026/6/mail
-- /de/drehzettel/901/week/2026/6/mail
-- /en/drehzettel/902/week/2026/6/mail
-- /en/drehzettel/903/week/2026/6/mail
-- /en/drehzettel/99999/week/2026/6/mail
-- /en/drehzettel/901/mail/settings
-- /de/drehzettel/902/mail/settings
-- /en/drehzettel/903/mail/settings
-- /en/drehzettel/904/mail/settings
-- /en/drehzettel/ruleset/
-- /de/drehzettel/ruleset/
-- /en/drehzettel/ruleset/view/tv_ffs_2024
-- /de/drehzettel/ruleset/view/tv_ffs_2024_reduced
-- /en/drehzettel/ruleset/view/quarter_hour
-- /en/drehzettel/ruleset/view/Mine
-- /en/drehzettel/ruleset/new/tv_ffs_2024
-- /en/drehzettel/ruleset/new/Mine
-- /de/drehzettel/ruleset/new/Mine
-- /en/drehzettel/ruleset/new/unknown
-- /en/drehzettel/ruleset/901/edit
-- /de/drehzettel/ruleset/902/edit
-- /en/drehzettel/ruleset/99999/edit
-- /en/drehzettel/ruleset/902/delete
-- /en/drehzettel/signature/
-- /de/drehzettel/signature/
-- /en/drehzettel/signature/delete
-- /en/drehzettel/901/week/2026/6/save
-- /en/timesheet/create
-- /en/timesheet/901/edit
-- /en/team/timesheet/create
-- /en/team/timesheet/901/edit
-- /en/team/timesheet/920/edit
-- /de/team/timesheet/924/edit
-- /en/contract?date=2026-02-01&user=2
-- /en/contract?date=2026-02-01
-- /en/admin/permissions
-- /en/admin/system-config/edit/drehzettel
-- /en/dashboard/
DELETE FROM kimai2_ext_drehzettel_azv_day;
DELETE FROM kimai2_ext_drehzettel_day;
DELETE FROM kimai2_ext_drehzettel_mail_log;
DELETE FROM kimai2_ext_drehzettel_mail_recipient;
DELETE FROM kimai2_ext_drehzettel_signature;
DELETE FROM kimai2_ext_drehzettel_engagement;
DELETE FROM kimai2_ext_drehzettel_ruleset;
DELETE FROM kimai2_timesheet WHERE id BETWEEN 901 AND 999;
DELETE FROM kimai2_ext_holiday_public;
DELETE FROM kimai2_ext_holiday_ph_group;
INSERT INTO kimai2_ext_holiday_ph_group (id, name) VALUES (981, 'Berlin');
INSERT INTO kimai2_ext_holiday_public (id, holiday_group_id, holiday_date, name, half_day) VALUES (981, 981, '2026-02-11', 'Film day', 0), (982, 981, '2026-04-03', 'Good Friday', 0);
DELETE FROM kimai2_user_preferences WHERE user_id = 2 AND name = 'public_holiday_group';
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (2, 'public_holiday_group', '981');
INSERT INTO kimai2_ext_drehzettel_engagement (id, user_id, project_id, role, pay_kind, gage_cents, catering_deduction_cents, valid_from, valid_to, ruleset_name, rules, pdf_options, activity_ids, azv, catering_default) VALUES
  (901, 2, 1, 'Gaffer', 'weekly', 170000, 950, '2026-01-01', NULL, 'TV FFS 2024', '{"name":"TV FFS 2024","defaultBreakMinutes":45,"breakRule":"excess_counts_as_work","freeBreakMinutes":45,"workRounding":{"unit":1,"mode":"nearest"},"surchargeRounding":{"unit":60,"mode":"up"},"dailyTiers":[{"after":600,"bp":2500},{"after":660,"bp":5000}],"weeklyTiers":[{"after":3000,"bp":2500},{"after":3300,"bp":5000}],"weeklyGageHours":50,"dailyGageHours":10,"night":{"from":1320,"to":360,"bp":2500},"categories":{"saturday":{"bp":2500,"basis":"hourly"},"sunday":{"bp":7500,"basis":"day_rate"},"holiday":{"bp":10000,"basis":"day_rate"}},"sixthDayBp":null,"seventhDayBp":null,"minDayMinutes":480,"travelDays":"excluded","shortDays":"minimum"}', NULL, NULL, NULL, 0),
  (902, 3, 2, 'Best <boy> & co', 'daily', 45000, 0, '2026-01-01', '2026-03-31', 'Quarter-Hour Ruleset', '{"name":"Quarter-Hour Ruleset","defaultBreakMinutes":45,"breakRule":"deduct_all","freeBreakMinutes":0,"workRounding":{"unit":15,"mode":"nearest"},"surchargeRounding":{"unit":1,"mode":"nearest"},"dailyTiers":[{"after":600,"bp":2500},{"after":660,"bp":5000},{"after":780,"bp":10000}],"weeklyTiers":[{"after":3000,"bp":2500},{"after":3300,"bp":5000}],"weeklyGageHours":50,"dailyGageHours":10,"night":{"from":1320,"to":360,"bp":2500},"categories":{"saturday":{"bp":2500,"basis":"hourly"},"sunday":{"bp":7500,"basis":"day_rate"},"holiday":{"bp":10000,"basis":"day_rate"}},"sixthDayBp":2500,"seventhDayBp":5000,"minDayMinutes":480,"travelDays":"excluded","shortDays":"worked"}', '["pay","notes"]', '[2, 3]', NULL, 1),
  (903, 2, 2, 'Electrician', 'weekly', 0, 0, '2025-05-01', NULL, 'TV FFS 2024 (80 %)', '{"name":"TV FFS 2024 (80 %)","defaultBreakMinutes":45,"breakRule":"excess_counts_as_work","freeBreakMinutes":45,"workRounding":{"unit":1,"mode":"nearest"},"surchargeRounding":{"unit":60,"mode":"up"},"dailyTiers":[{"after":480,"bp":2500},{"after":660,"bp":5000}],"weeklyTiers":[{"after":2400,"bp":2500}],"weeklyGageHours":40,"dailyGageHours":8,"night":{"from":1320,"to":360,"bp":2500},"categories":{"saturday":{"bp":2500,"basis":"hourly"},"sunday":{"bp":7500,"basis":"day_rate"},"holiday":{"bp":10000,"basis":"day_rate"}},"sixthDayBp":null,"seventhDayBp":null,"minDayMinutes":480,"travelDays":"excluded","shortDays":"minimum"}', NULL, '[]', 1, 1),
  (904, 1, 1, 'Größe', 'daily', 61234, 1234, '2026-02-01', NULL, 'Mine', '{"name": "Mine", "defaultBreakMinutes": 45, "breakRule": "excess_counts_as_work", "freeBreakMinutes": 30, "workRounding": {"unit": 30, "mode": "up"}, "surchargeRounding": {"unit": 1, "mode": "nearest"}, "dailyTiers": [{"after": 600, "bp": 2500}, {"after": 660, "bp": 5000}, {"after": 780, "bp": 10000}], "weeklyTiers": [], "weeklyGageHours": 50, "dailyGageHours": 10, "night": {"from": 1200, "to": 300, "bp": 1250}, "categories": {"saturday": {"bp": 2500, "basis": "hourly"}, "sunday": {"bp": 7500, "basis": "day_rate"}, "holiday": {"bp": 10000, "basis": "day_rate"}}, "sixthDayBp": 2500, "seventhDayBp": 5000, "minDayMinutes": 480, "travelDays": "counted", "shortDays": "minimum"}', '["break","tiers","night","under","catering","day_type","pay","all_weekdays","weekly_overtime","notes","signature_lines","signature_image","rounding_note"]', NULL, 0, 0),
  (905, 2, 1, 'Earlier', 'weekly', 150000, 0, '2025-06-01', '2025-12-31', 'TV FFS 2024', '{"name":"TV FFS 2024","defaultBreakMinutes":45,"breakRule":"excess_counts_as_work","freeBreakMinutes":45,"workRounding":{"unit":1,"mode":"nearest"},"surchargeRounding":{"unit":60,"mode":"up"},"dailyTiers":[{"after":600,"bp":2500},{"after":660,"bp":5000}],"weeklyTiers":[{"after":3000,"bp":2500},{"after":3300,"bp":5000}],"weeklyGageHours":50,"dailyGageHours":10,"night":{"from":1320,"to":360,"bp":2500},"categories":{"saturday":{"bp":2500,"basis":"hourly"},"sunday":{"bp":7500,"basis":"day_rate"},"holiday":{"bp":10000,"basis":"day_rate"}},"sixthDayBp":null,"seventhDayBp":null,"minDayMinutes":480,"travelDays":"excluded","shortDays":"minimum"}', NULL, NULL, 0, 0);
INSERT INTO kimai2_ext_drehzettel_ruleset (id, name, rules) VALUES
  (901, 'Mine', '{"name": "Mine", "defaultBreakMinutes": 45, "breakRule": "excess_counts_as_work", "freeBreakMinutes": 30, "workRounding": {"unit": 30, "mode": "up"}, "surchargeRounding": {"unit": 1, "mode": "nearest"}, "dailyTiers": [{"after": 600, "bp": 2500}, {"after": 660, "bp": 5000}, {"after": 780, "bp": 10000}], "weeklyTiers": [], "weeklyGageHours": 50, "dailyGageHours": 10, "night": {"from": 1200, "to": 300, "bp": 1250}, "categories": {"saturday": {"bp": 2500, "basis": "hourly"}, "sunday": {"bp": 7500, "basis": "day_rate"}, "holiday": {"bp": 10000, "basis": "day_rate"}}, "sixthDayBp": 2500, "seventhDayBp": 5000, "minDayMinutes": 480, "travelDays": "counted", "shortDays": "minimum"}'),
  (902, 'A <b> set', '{"name":"A <b> set","defaultBreakMinutes":45,"breakRule":"excess_counts_as_work","freeBreakMinutes":45,"workRounding":{"unit":1,"mode":"nearest"},"surchargeRounding":{"unit":60,"mode":"up"},"dailyTiers":[{"after":480,"bp":2500},{"after":660,"bp":5000}],"weeklyTiers":[{"after":2400,"bp":2500}],"weeklyGageHours":40,"dailyGageHours":8,"night":{"from":1320,"to":360,"bp":2500},"categories":{"saturday":{"bp":2500,"basis":"hourly"},"sunday":{"bp":7500,"basis":"day_rate"},"holiday":{"bp":10000,"basis":"day_rate"}},"sixthDayBp":null,"seventhDayBp":null,"minDayMinutes":480,"travelDays":"excluded","shortDays":"minimum"}');
INSERT INTO kimai2_timesheet (id, user, project_id, activity_id, start_time, end_time, duration, break, description, rate, exported, timezone, billable, category, date_tz, internal_rate) VALUES
  (901, 2, 1, 1, '2026-02-02 07:00:00', '2026-02-02 18:30:00', 41400, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-02', 0),
  (902, 2, 1, 1, '2026-02-03 07:10:00', '2026-02-03 19:52:00', 45720, 0, 'Studio', 0, 0, 'UTC', 1, 'work', '2026-02-03', 0),
  (903, 2, 1, 1, '2026-02-04 08:00:00', '2026-02-04 22:40:00', 52800, 0, 'Two
lines <i>', 0, 0, 'UTC', 1, 'work', '2026-02-04', 0),
  (904, 2, 1, 1, '2026-02-05 09:00:00', '2026-02-05 20:15:00', 40500, 0, '', 0, 1, 'UTC', 1, 'work', '2026-02-05', 0),
  (905, 2, 1, 1, '2026-02-06 06:30:00', '2026-02-06 17:00:00', 37800, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-06', 0),
  (906, 2, 1, 1, '2026-02-07 10:00:00', '2026-02-07 19:00:00', 32400, 0, 'x', 0, 0, 'UTC', 1, 'work', '2026-02-07', 0),
  (907, 2, 1, 1, '2026-02-08 11:00:00', '2026-02-08 16:20:00', 19200, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-08', 0),
  (908, 2, 1, 1, '2026-02-09 16:00:00', '2026-02-10 02:30:00', 37800, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-09', 0),
  (909, 2, 1, 1, '2026-02-10 14:00:00', '2026-02-10 23:59:00', 35940, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-10', 0),
  (910, 2, 1, 1, '2026-02-11 08:00:00', '2026-02-11 19:10:00', 40200, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-11', 0),
  (911, 2, 1, 1, '2026-02-12 18:00:00', '2026-02-13 04:00:00', 36000, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-12', 0),
  (912, 2, 1, 1, '2026-02-13 18:30:00', '2026-02-14 03:00:00', 30600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-13', 0),
  (913, 2, 1, 1, '2026-02-14 19:00:00', '2026-02-15 01:00:00', 21600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-02-14', 0),
  (914, 2, 1, 2, '2026-02-16 08:00:00', '2026-02-16 11:00:00', 10800, 0, 'part', 0, 0, 'UTC', 1, 'work', '2026-02-16', 0),
  (915, 2, 1, 2, '2026-02-16 12:00:00', '2026-02-16 15:00:00', 10800, 0, 'part', 0, 0, 'UTC', 1, 'work', '2026-02-16', 0),
  (916, 2, 1, 2, '2026-02-17 08:00:00', '2026-02-17 09:00:00', 3600, 0, 'part', 0, 0, 'UTC', 1, 'work', '2026-02-17', 0),
  (917, 2, 1, 2, '2026-02-18 06:00:00', '2026-02-18 22:00:00', 57600, 0, 'part', 0, 0, 'UTC', 1, 'work', '2026-02-18', 0),
  (918, 2, 1, 2, '2026-02-20 09:00:00', '2026-02-20 19:45:00', 38700, 0, 'part', 0, 0, 'UTC', 1, 'work', '2026-02-20', 0),
  (919, 3, 2, 2, '2026-02-02 07:00:00', '2026-02-02 18:30:00', 41400, 0, 'lead', 0, 0, 'UTC', 1, 'work', '2026-02-02', 0),
  (920, 3, 2, 2, '2026-02-03 07:10:00', '2026-02-03 19:52:00', 45720, 0, 'lead', 0, 0, 'UTC', 1, 'work', '2026-02-03', 0),
  (921, 3, 2, 2, '2026-02-08 07:00:00', '2026-02-08 21:00:00', 50400, 0, 'lead', 0, 0, 'UTC', 1, 'work', '2026-02-08', 0),
  (922, 1, 1, 1, '2026-02-02 07:00:00', '2026-02-02 18:30:00', 41400, 0, 'boss', 0, 0, 'UTC', 1, 'work', '2026-02-02', 0),
  (923, 1, 1, 1, '2026-02-03 07:10:00', '2026-02-03 23:52:00', 60120, 0, 'boss', 0, 0, 'UTC', 1, 'work', '2026-02-03', 0),
  (924, 1, 1, 1, '2026-02-07 07:00:00', '2026-02-07 21:00:00', 50400, 0, 'boss', 0, 0, 'UTC', 1, 'work', '2026-02-07', 0),
  (925, 1, 1, 1, '2026-02-08 07:00:00', '2026-02-08 21:00:00', 50400, 0, 'boss', 0, 0, 'UTC', 1, 'work', '2026-02-08', 0),
  (926, 2, 2, 3, '2026-01-01 20:00:00', '2026-01-01 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-01', 0),
  (927, 2, 2, 3, '2026-01-02 20:00:00', '2026-01-02 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-02', 0),
  (928, 2, 2, 3, '2026-01-03 20:00:00', '2026-01-03 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-03', 0),
  (929, 2, 2, 3, '2026-01-04 20:00:00', '2026-01-04 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-04', 0),
  (930, 2, 2, 3, '2026-01-05 20:00:00', '2026-01-05 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-05', 0),
  (931, 2, 2, 3, '2026-01-06 20:00:00', '2026-01-06 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-06', 0),
  (932, 2, 2, 3, '2026-01-07 20:00:00', '2026-01-07 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-07', 0),
  (933, 2, 2, 3, '2026-01-08 20:00:00', '2026-01-08 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-08', 0),
  (934, 2, 2, 3, '2026-01-09 20:00:00', '2026-01-09 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-09', 0),
  (935, 2, 2, 3, '2026-01-10 20:00:00', '2026-01-10 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-10', 0),
  (936, 2, 2, 3, '2026-01-11 20:00:00', '2026-01-11 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-11', 0),
  (937, 2, 2, 3, '2026-01-12 20:00:00', '2026-01-12 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-12', 0),
  (938, 2, 2, 3, '2026-01-13 20:00:00', '2026-01-13 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-13', 0),
  (939, 2, 2, 3, '2026-01-14 20:00:00', '2026-01-14 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-14', 0),
  (940, 2, 2, 3, '2026-01-15 20:00:00', '2026-01-15 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-15', 0),
  (941, 2, 2, 3, '2026-01-16 20:00:00', '2026-01-16 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-16', 0),
  (942, 2, 2, 3, '2026-01-17 20:00:00', '2026-01-17 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-17', 0),
  (943, 2, 2, 3, '2026-01-18 20:00:00', '2026-01-18 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-18', 0),
  (944, 2, 2, 3, '2026-01-19 20:00:00', '2026-01-19 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-19', 0),
  (945, 2, 2, 3, '2026-01-20 20:00:00', '2026-01-20 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-20', 0),
  (946, 2, 2, 3, '2026-01-21 20:00:00', '2026-01-21 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-21', 0),
  (947, 2, 2, 3, '2026-01-22 20:00:00', '2026-01-22 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-22', 0),
  (948, 2, 2, 3, '2026-01-23 20:00:00', '2026-01-23 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-23', 0),
  (949, 2, 2, 3, '2026-01-24 20:00:00', '2026-01-24 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-24', 0),
  (950, 2, 2, 3, '2026-01-25 20:00:00', '2026-01-25 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-25', 0),
  (951, 2, 2, 3, '2026-01-26 20:00:00', '2026-01-26 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-26', 0),
  (952, 2, 2, 3, '2026-01-27 20:00:00', '2026-01-27 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-27', 0),
  (953, 2, 2, 3, '2026-01-28 20:00:00', '2026-01-28 23:30:00', 12600, 0, NULL, 0, 0, 'UTC', 1, 'work', '2026-01-28', 0);
INSERT INTO kimai2_ext_drehzettel_day (id, engagement_id, day_date, break_minutes, catering, category, day_type, production_day, extra_pay_cents, shooting_day_number) VALUES
  (901, 901, '2026-02-02', 45, 'yes', NULL, 'workday', 1, 0, 12),
  (902, 901, '2026-02-03', 75, 'no', NULL, 'workday', NULL, 2500, 13),
  (903, 901, '2026-02-04', 0, 'yes', 'holiday', 'workday', 3, 0, NULL),
  (904, 901, '2026-02-07', NULL, 'yes', NULL, 'travel', NULL, 0, NULL),
  (905, 901, '2026-02-08', NULL, 'no', 'workday', 'workday', 7, 0, 999),
  (906, 901, '2026-02-18', 60, 'no', NULL, 'travel', NULL, -500, NULL),
  (907, 902, '2026-02-03', 30, 'yes', NULL, 'workday', 6, 0, NULL),
  (908, 904, '2026-02-08', 90, 'yes', NULL, 'workday', 7, 10000, 40),
  (909, 901, '2026-05-04', 30, 'no', NULL, 'workday', NULL, 0, NULL);
INSERT INTO kimai2_ext_drehzettel_azv_day (id, engagement_id, date) VALUES
  (901, 901, '2026-02-24'),
  (902, 903, '2026-02-04');
INSERT INTO kimai2_ext_drehzettel_mail_recipient (id, engagement_id, email, subject, body, rhythm, weekday, hour, last_slot) VALUES
  (901, 901, 'office@example.test', NULL, NULL, 'weekly', 1, 7, NULL),
  (902, 902, 'lead@example.test', 'Sheet %period% <x>', 'Hello %name%,

here is %project% %week%.

Bye', 'monthly', 3, 18, NULL),
  (903, 904, 'boss@example.test', NULL, NULL, 'off', 5, 0, NULL);
-- The automatic mails of this week and this month are already sent.
UPDATE kimai2_ext_drehzettel_mail_recipient SET last_slot = CONCAT(DATE(UTC_TIMESTAMP() - INTERVAL 7 HOUR)
  - INTERVAL WEEKDAY(UTC_TIMESTAMP() - INTERVAL 7 HOUR) DAY, 'T07:00:00+00:00') WHERE id = 901;
UPDATE kimai2_ext_drehzettel_mail_recipient
  SET last_slot = DATE_FORMAT(UTC_TIMESTAMP() - INTERVAL 18 HOUR, '%Y-%m-01T18:00:00+00:00') WHERE id = 902;
INSERT INTO kimai2_ext_drehzettel_mail_log (id, engagement_id, attempted_at, slot, mail_trigger, status, recipient, period_from, period_to, attempts, error) VALUES
  (901, 901, '2026-02-09T07:00:12+00:00', '2026-02-09T07:00:00+00:00', 'automatic', 'sent', 'office@example.test', '2026-02-02', '2026-02-08', 1, NULL),
  (902, 901, '2026-02-16T08:00:12+00:00', '2026-02-16T07:00:00+00:00', 'automatic', 'failed', 'office@example.test', '2026-02-09', '2026-02-15', 3, 'Connection <refused>'),
  (903, 901, '2026-02-23T07:00:12+00:00', '2026-02-23T07:00:00+00:00', 'automatic', 'skipped', 'office@example.test', '2026-02-16', '2026-02-22', 1, NULL),
  (904, 902, '2026-02-23T07:00:12+00:00', NULL, 'manual', 'sent', 'lead@example.test', '2026-02-01', '2026-02-28', 1, NULL);
INSERT INTO kimai2_ext_drehzettel_signature (id, user_id, mime, data) VALUES
  (901, 2, 'image/png', 'iVBORw0KGgoAAAANSUhEUgAAAAwAAAAGCAIAAAB4jOjWAAAAEUlEQVR4nGMQUGggiBiGqiIAWRkxgV1gjzUAAAAASUVORK5CYII=');
DELETE FROM kimai2_timesheet WHERE id = 990;
INSERT INTO kimai2_ext_drehzettel_engagement (id, user_id, project_id, role, pay_kind, gage_cents, catering_deduction_cents, valid_from, valid_to, ruleset_name, rules, pdf_options, activity_ids, azv, catering_default) VALUES
  (906, 3, 3, 'Broken rules', 'weekly', 100000, 0, '2026-01-01', NULL, 'Mine', '{"name": "Quarter-Hour Ruleset", "defaultBreakMinutes": 45, "breakRule": "deduct_all", "freeBreakMinutes": 0, "workRounding": {"unit": 15, "mode": "nearest"}, "surchargeRounding": {"unit": 1, "mode": "nearest"}, "dailyTiers": [{"after": 600, "bp": 2500}, {"after": 660, "bp": 5000}, {"after": 780, "bp": 10000}], "weeklyTiers": [{"after": 3000, "bp": 2500}, {"after": 3300, "bp": 5000}], "weeklyGageHours": 0, "dailyGageHours": 0, "night": {"from": 1320, "to": 360, "bp": 2500}, "categories": {"saturday": {"bp": 2500, "basis": "hourly"}, "sunday": {"bp": 7500, "basis": "day_rate"}, "holiday": {"bp": 10000, "basis": "day_rate"}}, "sixthDayBp": 2500, "seventhDayBp": 5000, "minDayMinutes": 480, "travelDays": "excluded", "shortDays": "worked"}', NULL, NULL, NULL, 0);
INSERT INTO kimai2_timesheet (id, user, project_id, activity_id, start_time, end_time, duration, rate, timezone, billable, category, date_tz) VALUES
  (990, 3, 3, 1, '2026-02-03 08:00:00', '2026-02-03 20:00:00', 43200, 0, 'UTC', 1, 'work', '2026-02-03');
