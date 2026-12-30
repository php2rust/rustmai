-- More tags than a select box can have, so the search has a text field.
-- /en/timesheet/?size=150
-- /en/timesheet/?tags=urgent,tag+7&size=150
-- /en/timesheet/?tags[]=1&size=150
-- /en/timesheet/create
INSERT INTO kimai2_tags (id, name, visible) SELECT 1000 + seq, CONCAT('tag ', seq), 1 FROM seq_1_to_500;
