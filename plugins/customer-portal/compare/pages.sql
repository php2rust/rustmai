-- The portals of all users.
-- signs in
-- /en/customer-portal
-- /de/customer-portal
-- /en/customer-portal/create
-- /en/customer-portal/create?type=customer
-- /en/customer-portal/create?type=project
-- /en/customer-portal/create?type=x
-- /en/customer-portal/901/customerAll
-- /en/customer-portal/901/wrong
-- /en/customer-portal/903/projectAll
-- /en/customer-portal/906/secretCustomer
-- /en/customer-portal/908/nothing
-- /en/customer-portal/999/x
-- /en/customer-portal/x/customerAll
-- /en/auth/customer-portal/customerAll?year=2026&month=3
-- /en/auth/customer-portal/secretCustomer
-- /en/homepage
-- /en/admin/permissions
DELETE FROM kimai2_customer_portals;
UPDATE kimai2_customers SET budget = 5000, time_budget = 360000, timezone = 'America/New_York', currency = 'USD' WHERE id = 1;
UPDATE kimai2_projects SET budget = 1000, time_budget = 36000, budget_type = 'month' WHERE id = 1;
UPDATE kimai2_timesheet SET hourly_rate = 55.5, description = NULL WHERE id = 105;
UPDATE kimai2_timesheet SET description = 'Two <b>lines</b>\nand more' WHERE id IN (103, 104);
INSERT INTO kimai2_customer_portals (id, customer_id, project_id, share_key, password, record_merge_mode, entry_user_visible, entry_rate_visible, annual_chart_visible, monthly_chart_visible, budget_stats_visible, time_budget_stats_visible) VALUES
  (901, 1, NULL, 'customerAll', NULL, 'NONE', 1, 1, 1, 1, 1, 1),
  (902, 1, NULL, 'customerPlain', NULL, 'NONE', 0, 0, 0, 0, 0, 0),
  (903, NULL, 1, 'projectAll', NULL, 'MERGE', 1, 1, 1, 1, 1, 1),
  (904, NULL, 1, 'projectFirst', NULL, 'MERGE_USE_FIRST_OF_DAY', 1, 0, 0, 1, 0, 1),
  (905, NULL, 2, 'projectLast', NULL, 'MERGE_USE_LAST_OF_DAY', 0, 1, 1, 0, 1, 0),
  (906, 1, NULL, 'secretCustomer', '$2y$04$GNz8AmRORgHpGSFZTV4uVOq1mANXUO7Vyq3qydJdIOcJ8CugIg4jK', 'MERGE', 1, 1, 0, 0, 0, 0),
  (907, NULL, 1, 'secretProject', '$2y$04$P7JAeOYSDnPvDBkv5ufYVO4cihdh61x.Xx1GC17fS1SkQhrBSVECG', 'NONE', 1, 1, 0, 0, 0, 0),
  (908, NULL, NULL, 'nothing', NULL, 'NONE', 0, 0, 0, 0, 0, 0),
  (909, 2, NULL, 'customerTwo', '', 'MERGE_USE_LAST_OF_DAY', 1, 1, 1, 1, 1, 1);
