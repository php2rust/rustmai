-- More tags than a select box can have, so the form has a text field.
INSERT INTO kimai2_tags (id, name, visible) SELECT 1000 + seq, CONCAT('tag ', seq), 1 FROM seq_1_to_500;
