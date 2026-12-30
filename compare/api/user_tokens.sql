INSERT INTO kimai2_access_token (user_id, token, name, expires_at)
SELECT id, SHA2('compare-token', 256), 'compare', NULL FROM kimai2_users WHERE username = 'worker'
UNION ALL
SELECT id, SHA2('compare-token-boss', 256), 'compare', NULL FROM kimai2_users WHERE username = 'boss'
UNION ALL
SELECT id, SHA2('compare-token-old', 256), 'compare', '2020-01-01 00:00:00' FROM kimai2_users WHERE username = 'worker'
UNION ALL
SELECT id, SHA2('compare-token-later', 256), 'compare', '2099-01-01 00:00:00' FROM kimai2_users WHERE username = 'worker';
