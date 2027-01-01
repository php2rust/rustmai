-- Clients, codes and tokens in each state, and a log.
-- signs in
-- /admin/oauth
-- /admin/oauth/
-- /admin/oauth/grants
-- /admin/oauth/grants?client=1
-- /admin/oauth/grants?client=2
-- /admin/oauth/grants?client=3
-- /admin/oauth/grants?client=999
-- /admin/oauth/grants?client=x
-- /admin/oauth/grants?client[]=1
-- /en/admin/oauth
-- /admin/mcp/audit
-- /admin/mcp/audit/1
-- /admin/mcp/audit/2
-- /admin/mcp/audit/3
-- /admin/mcp/audit/4
-- /admin/mcp/audit/999
-- /admin/mcp/audit/x
-- /en/admin/system-config/
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=10&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=10&mcp_audit_toolbar_form%5Bpage%5D=2&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=10&mcp_audit_toolbar_form%5Bpage%5D=7&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=10&mcp_audit_toolbar_form%5Bpage%5D=99&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=25&mcp_audit_toolbar_form%5Bpage%5D=3&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=toolName&mcp_audit_toolbar_form%5Border%5D=ASC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=status&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=durationMs&mcp_audit_toolbar_form%5Border%5D=asc
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=nope&mcp_audit_toolbar_form%5Border%5D=nope
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=ip&mcp_audit_toolbar_form%5Border%5D=DESC
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=10.0.0
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=agent+3
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=req-5
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=%25
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=nothing+like+this
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bdaterange%5D=2026-12-01+-+2026-12-05
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bdaterange%5D=12%2F1%2F2026+-+12%2F5%2F2026
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bdaterange%5D=x
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bclients%5D%5B%5D=1
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bclients%5D%5B%5D=1&mcp_audit_toolbar_form%5Bclients%5D%5B%5D=2
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bclients%5D%5B%5D=999
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Busers%5D%5B%5D=2
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Busers%5D%5B%5D=981
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Btools%5D%5B%5D=kimai.get_me
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Btools%5D%5B%5D=nope
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bstatuses%5D%5B%5D=error
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bstatuses%5D%5B%5D=unauthorized&mcp_audit_toolbar_form%5Bstatuses%5D%5B%5D=success
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=50&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5Bstatuses%5D%5B%5D=x
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=10&mcp_audit_toolbar_form%5Bpage%5D=2&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC&mcp_audit_toolbar_form%5BsearchTerm%5D=agent&mcp_audit_toolbar_form%5Bmore%5D=1&mcp_audit_toolbar_form%5Bstatuses%5D%5B%5D=success&mcp_audit_toolbar_form%5Busers%5D%5B%5D=1
-- /admin/mcp/audit?mcp_audit_toolbar_form%5Bsize%5D=11&mcp_audit_toolbar_form%5Bpage%5D=1&mcp_audit_toolbar_form%5BorderBy%5D=createdAt&mcp_audit_toolbar_form%5Border%5D=DESC
-- /oauth/authorize
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&state=abc&scope=read+write
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&scope=++a++b+
-- /oauth/authorize?client_id=nope&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=secret_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=scoped_client&response_type=code&redirect_uri=https%3A%2F%2Fscoped.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&scope=read
-- /oauth/authorize?client_id=scoped_client&response_type=code&redirect_uri=https%3A%2F%2Fscoped.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&scope=admin&state=1
-- /oauth/authorize?client_id=pub_client&response_type=token&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=plain
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&x=1
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=short&code_challenge_method=S256
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fevil.example.com&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=pub_client&response_type=code&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id[]=1&response_type=code
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=https%3A%2F%2Fclient.example.com%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&state[]=1
-- /oauth/authorize?client_id=pub_client&response_type=code&redirect_uri=http%3A%2F%2F127.0.0.1%3A5555%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
-- /oauth/authorize?client_id=local_client&response_type=code&redirect_uri=http%3A%2F%2F127.0.0.1%3A5555%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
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
