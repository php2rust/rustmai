-- One user cannot sign in, and one has a password in another system.
INSERT INTO kimai2_configuration (name, value) VALUES ('user.password_reset', '1');
INSERT INTO kimai2_users (id, username, email, password, enabled, registration_date, roles, auth, system_account) VALUES
  (501, 'off', 'off@example.com', 'x', 0, '2026-01-05 23:30:00', '[]', 'kimai', 0),
  (502, 'gone', 'gone@example.com', 'x', 1, '2026-01-05 23:30:00', '[]', 'saml', 0);
