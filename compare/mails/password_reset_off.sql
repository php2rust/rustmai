-- A user cannot make an account and cannot ask for a new password.
INSERT INTO kimai2_configuration (name, value) VALUES ('user.password_reset', '0'), ('user.registration', '0');
