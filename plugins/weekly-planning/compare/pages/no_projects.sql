-- No visible project.
-- signs in
-- /en/weekly-planning
-- /en/weekly-planning/assignments
-- /en/weekly-planning/deviations
DELETE FROM kimai2_weekly_planning_periods;
UPDATE kimai2_projects SET visible = 0;
