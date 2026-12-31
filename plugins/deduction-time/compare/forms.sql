-- The first activity is a deduction.
INSERT INTO kimai2_activities_meta (activity_id, name, value, visible) VALUES (1, 'is_deduction', '1', 1);
UPDATE kimai2_activities SET project_id = NULL;
