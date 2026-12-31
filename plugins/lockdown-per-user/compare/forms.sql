-- The records of March are locked for one user.
INSERT INTO kimai2_user_preferences (user_id, name, value) SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'lockdown_period_start' AS name, 'first day of march 2026 00:00:00' AS value UNION
  SELECT 'lockdown_period_end', 'last day of march 2026 23:59:59' UNION
  SELECT 'lockdown_period_timezone', 'America/New_York' UNION
  SELECT 'lockdown_grace_period', '+10 days'
) p WHERE u.username = 'worker';
