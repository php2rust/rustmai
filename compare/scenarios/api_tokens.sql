-- The page with the API tokens of a user, and the form for a new one.
-- signs in
-- /en/profile/worker/api-token
-- /en/profile/worker/api-token?hide-token=1
-- /en/profile/lead/api-token
-- /en/profile/boss/api-token
-- /en/profile/zoe/api-token
-- /en/profile/none/api-token
-- /de/profile/worker/api-token
-- /en/profile/worker/create-access-token
-- /en/profile/lead/create-access-token
-- /en/profile/boss/create-access-token
-- /en/profile/zoe/create-access-token
-- /ja/profile/worker/create-access-token
INSERT INTO kimai2_users (id, username, email, password, enabled, registration_date, roles, auth, system_account, totp_enabled)
VALUES (500, 'zoe', 'zoe@example.com', 'x', 1, '2026-01-01 00:00:00', '["ROLE_ADMIN"]', 'kimai', 0, 0);
INSERT INTO kimai2_access_token (user_id, token, name, last_usage, expires_at)
SELECT id, SHA2(CONCAT('compare-1-', username), 256), 'compare', '2026-05-06 21:30:00', NULL FROM kimai2_users
UNION ALL
SELECT id, SHA2(CONCAT('compare-2-', username), 256), 'compare', NULL, '2026-05-06 21:59:59' FROM kimai2_users WHERE id < 4
UNION ALL
SELECT id, SHA2(CONCAT('compare-3-', username), 256), 'compare', '2026-05-06 21:30:00', '2099-01-01 14:59:59' FROM kimai2_users WHERE id < 4;
