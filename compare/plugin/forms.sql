DELETE FROM kimai2_ext_example;
INSERT INTO kimai2_ext_example (id, name, records, other) VALUES (1, 'First', '1,2', ''), (2, 'Second', '3', '4');
REPLACE INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'example_mood', 'fine' FROM kimai2_users WHERE username = 'worker';
