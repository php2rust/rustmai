DELETE FROM kimai2_customer_portals;
UPDATE kimai2_customers SET budget = 5000, time_budget = 360000, timezone = 'America/New_York', currency = 'USD' WHERE id = 1;
UPDATE kimai2_projects SET budget = 1000, time_budget = 36000, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_timesheet SET hourly_rate = 55.5, description = NULL WHERE id = 105;
UPDATE kimai2_timesheet SET description = 'Two <b>lines</b>\nand more' WHERE id IN (103, 104);
INSERT INTO kimai2_customer_portals (id, customer_id, project_id, share_key, password, record_merge_mode, entry_user_visible, entry_rate_visible, annual_chart_visible, monthly_chart_visible, budget_stats_visible, time_budget_stats_visible) VALUES
  (901, 1, NULL, 'xcustomerAll', NULL, 'NONE', 1, 1, 1, 1, 1, 1),
  (902, 1, NULL, 'xcustomerPlain', NULL, 'NONE', 0, 0, 0, 0, 0, 0),
  (903, NULL, 1, 'xprojectAll', NULL, 'MERGE', 1, 1, 1, 1, 1, 1),
  (904, NULL, 1, 'xprojectFirst', NULL, 'MERGE_USE_FIRST_OF_DAY', 1, 0, 0, 1, 0, 1),
  (905, NULL, 2, 'xprojectLast', NULL, 'MERGE_USE_LAST_OF_DAY', 0, 1, 1, 0, 1, 0),
  (906, 1, NULL, 'xsecretCustomer', '$2y$04$GNz8AmRORgHpGSFZTV4uVOq1mANXUO7Vyq3qydJdIOcJ8CugIg4jK', 'MERGE', 1, 1, 0, 0, 0, 0),
  (907, NULL, 1, 'xsecretProject', '$2y$04$P7JAeOYSDnPvDBkv5ufYVO4cihdh61x.Xx1GC17fS1SkQhrBSVECG', 'NONE', 1, 1, 0, 0, 0, 0),
  (908, NULL, NULL, 'xnothing', NULL, 'NONE', 0, 0, 0, 0, 0, 0),
  (909, 2, NULL, 'xcustomerTwo', '', 'MERGE_USE_LAST_OF_DAY', 1, 1, 1, 1, 1, 1);
