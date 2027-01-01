-- The clients and tokens of an agent, and some records.
DELETE FROM kimai2_mcp_audit_log;
DELETE FROM kimai2_oauth_refresh_tokens;
DELETE FROM kimai2_oauth_access_tokens;
DELETE FROM kimai2_oauth_authorization_codes;
DELETE FROM kimai2_oauth_clients;
INSERT INTO kimai2_oauth_clients (id, client_id, name, secret, redirect_uris, allowed_scopes, is_confidential, created_at)
VALUES (1, 'pub_client', 'Public client', NULL, '["https://client.example.com/cb"]', '[]', 0, '2026-01-01 00:00:00');
INSERT INTO kimai2_users (id, username, email, password, enabled, roles, registration_date)
VALUES (981, 'gone', 'gone@example.com', 'x', 0, '[]', '2026-01-01 00:00:00');
INSERT INTO kimai2_oauth_access_tokens (id, client_id, user_id, token, scope, last_usage, expires_at, created_at) VALUES
  (1, 1, 1, 'tokenboss', NULL, NULL, '2036-01-01 00:00:00', '2026-01-01 00:00:00'),
  (2, 1, 2, 'tokenworker', NULL, NULL, '2036-01-01 00:00:00', '2026-01-01 00:00:00'),
  (3, 1, 3, 'tokenlead', NULL, NULL, '2036-01-01 00:00:00', '2026-01-01 00:00:00'),
  (4, 1, 1, 'tokenold', NULL, NULL, '2026-01-02 00:00:00', '2026-01-01 00:00:00'),
  (5, 1, 981, 'tokendisabled', NULL, NULL, '2036-01-01 00:00:00', '2026-01-01 00:00:00');
INSERT INTO kimai2_teams (id, name, color) VALUES (1, 'A', '#112233');
INSERT INTO kimai2_users_teams (user_id, team_id, teamlead) VALUES (2, 1, 0), (3, 1, 1);
UPDATE kimai2_customers SET number = '0001', company = 'Firm', country = 'DE', currency = 'EUR', phone = '0123',
  email = 'a@example.com', homepage = 'https://example.com', vat_id = 'DE1', contact = 'Zoé', address = 'Street 1\nCity',
  comment = 'About <b>' WHERE id = 1;
UPDATE kimai2_projects SET number = 'P-1', order_number = 'O-1', order_date = '2026-01-05 00:00:00',
  start = '2026-01-01 00:00:00', end = '2026-12-31 23:59:59', timezone = 'Asia/Tokyo', comment = 'Text' WHERE id = 1;
UPDATE kimai2_activities SET number = 'A-1', comment = 'Text' WHERE id = 1;
INSERT INTO kimai2_timesheet (id, user, activity_id, project_id, start_time, end_time, duration, description, rate,
  fixed_rate, hourly_rate, exported, timezone, internal_rate, billable, category, date_tz, break) VALUES
  (901, 1, 1, 1, '2026-05-02 08:00:00', '2026-05-02 10:00:00', 7200, 'Of boss', 100, NULL, 50, 0, 'UTC', 80, 1, 'work', '2026-05-02', 0),
  (902, 2, 2, 1, '2026-05-03 08:00:00', '2026-05-03 10:30:00', 8400, 'With all', 75, 75, NULL, 0, 'Europe/Berlin', 75, 0, 'work', '2026-05-03', 600);
INSERT INTO kimai2_timesheet_tags (timesheet_id, tag_id) VALUES (902, 1), (902, 2);
