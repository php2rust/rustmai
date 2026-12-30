INSERT INTO kimai2_users (id, username, email, password, enabled, registration_date, roles, auth, system_account, totp_enabled)
VALUES (500, 'zoe', 'zoe@example.com', 'x', 1, '2026-01-01 00:00:00', '["ROLE_ADMIN"]', 'kimai', 0, 0);
INSERT INTO kimai2_access_token (id, user_id, token, name)
SELECT 700 + id, id, SHA2(CONCAT('compare-', username), 256), 'compare' FROM kimai2_users WHERE id < 4
UNION ALL
SELECT 705, 500, SHA2('compare-zoe', 256), 'compare';
