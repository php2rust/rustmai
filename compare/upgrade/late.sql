-- Rows for a database before `Version20260802183206`, whose language for new users is empty.
INSERT INTO kimai2_users (id, username, email, password, enabled, roles) VALUES
  (1, 'one', 'one@example.test', 'x', 1, 'a:1:{i:0;s:10:"ROLE_ADMIN";}'), (2, 'two', 'two@example.test', 'x', 1, 'a:0:{}');
INSERT INTO kimai2_user_preferences (user_id, name, value) VALUES (1, 'language', 'en_GB'), (2, 'language', 'pt_BR');
INSERT INTO kimai2_configuration (name, value) VALUES ('defaults.user.language', '');
INSERT INTO kimai2_customers (id, name, visible, country, currency, timezone) VALUES (1, 'A', 1, 'DE', 'EUR', 'Europe/Berlin');
