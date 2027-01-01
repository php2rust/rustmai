-- Clients, codes and tokens in each state, and a log.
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
INSERT INTO kimai2_oauth_clients (id, client_id, name, secret, redirect_uris, allowed_scopes, is_confidential, created_at) VALUES
  (2, 'secret_client', 'Ä secret <client>', '$2y$04$Nd8xKgxF0rrvxNNF2.l2IOxIOrhE/Jls5KOcsWdNKwfARSAvK8UyW', '["https://client.example.com/cb", "https://b.example.com/"]', '[]', 1, '2026-02-01 10:00:00'),
  (3, 'scoped_client', 'Scoped', NULL, '["https://scoped.example.com/cb"]', '["read", "write"]', 0, '2026-02-02 10:00:00'),
  (4, 'local_client', 'Local', NULL, '["http://127.0.0.1/cb"]', '[]', 0, '2026-02-03 10:00:00');
INSERT INTO kimai2_oauth_authorization_codes (id, client_id, user_id, code, redirect_uri, scope, code_challenge, code_challenge_method, expires_at, used_at, created_at) VALUES
  (1, 1, 1, 'code1', 'https://client.example.com/cb', NULL, 'x', 'S256', '2036-01-01 00:00:00', NULL, '2026-03-01 00:00:00'),
  (2, 1, 2, 'code2', 'https://client.example.com/cb', 'read write', 'x', 'S256', '2026-03-01 00:05:00', NULL, '2026-03-01 00:00:00'),
  (3, 2, 3, 'code3', 'https://client.example.com/cb', NULL, NULL, NULL, '2036-01-01 00:00:00', '2026-03-02 00:01:00', '2026-03-02 00:00:00'),
  (4, 2, 1, 'code4', 'https://client.example.com/cb', NULL, NULL, NULL, '2036-01-01 00:00:00', NULL, '2026-03-02 00:00:00');
INSERT INTO kimai2_oauth_access_tokens (id, client_id, user_id, token, scope, last_usage, expires_at, created_at) VALUES
  (6, 2, 1, 'token6', 'read', '2026-03-02 10:00:00', '2036-01-01 00:00:00', '2026-03-02 00:00:00'),
  (7, 2, 1, 'token7', NULL, NULL, '2026-03-02 01:00:00', '2026-03-02 00:00:00');
INSERT INTO kimai2_oauth_refresh_tokens (id, client_id, user_id, access_token_id, token, scope, expires_at, revoked_at, created_at) VALUES
  (1, 1, 1, 1, 'refresh1', NULL, '2036-01-01 00:00:00', NULL, '2026-03-01 00:00:00'),
  (2, 1, 2, NULL, 'refresh2', 'read write', '2036-01-01 00:00:00', NULL, '2026-03-02 00:00:00'),
  (3, 2, 1, 6, 'refresh3', NULL, '2036-01-01 00:00:00', '2026-03-03 00:00:00', '2026-03-02 00:00:00'),
  (4, 2, 1, 7, 'refresh4', NULL, '2036-01-01 00:00:00', '2026-03-03 00:00:00', '2026-03-02 00:00:00'),
  (5, 2, 3, NULL, 'refresh5', NULL, '2026-03-03 00:00:00', NULL, '2026-03-02 00:00:00');
INSERT INTO kimai2_mcp_audit_log (id, user_id, client_id, client_label, tool_name, status, error_message, arguments, duration_ms, ip, user_agent, request_id, created_at)
SELECT seq, 1 + seq % 3, ELT(1 + seq % 4, 1, 2, NULL, NULL), ELT(1 + seq % 4, 'Public client', 'Ä secret <client>', 'Deleted', NULL),
  ELT(1 + seq % 3, 'kimai.get_me', 'kimai.list_tags', 'kimai.nope'), ELT(1 + seq % 5, 'success', 'success', 'success', 'error', 'unauthorized'),
  IF(seq % 5 > 2, CONCAT('Error <', seq, '>'), NULL), ELT(1 + seq % 4, '{"id": 5, "text": "ü/<b>", "list": [1, {"a": null}]}', '[]', NULL, '{"name": "***"}'),
  ELT(1 + seq % 3, 5, 1500, NULL), ELT(1 + seq % 3, CONCAT('10.0.0.', seq), '::1', NULL), ELT(1 + seq % 2, CONCAT('agent ', seq), NULL),
  IF(seq % 5 = 0, CONCAT('req-', seq), NULL), '2026-12-20 23:30:00' - INTERVAL seq * 9 HOUR FROM seq_1_to_70;
INSERT INTO kimai2_mcp_audit_log (id, user_id, client_id, client_label, tool_name, status, created_at) VALUES
  (901, 1, NULL, NULL, 'kimai.old', 'success', '2026-01-01 00:00:00'), (902, 981, NULL, NULL, 'kimai.old', 'success', '2026-01-01 00:00:00');
