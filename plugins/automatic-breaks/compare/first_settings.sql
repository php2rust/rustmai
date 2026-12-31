-- Settings of version 1.0, with fields that the page converts.
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'B team', '#112233'), (2, 'A team', NULL);
INSERT INTO kimai2_configuration (name, value) VALUES
  ('automatic_breaks.policy', '{"enabled": false, "firstThreshold": 23400, "firstBreak": 1200, "secondThreshold": 34200, "secondBreak": 3000, "maximumWork": 43200, "resetGap": 300, "workdayGap": 43200, "excludedTeams": [2, 7]}');
