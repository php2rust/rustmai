-- The usual dashboard, and the chart of other weeks.
-- /en/dashboard/
-- /en/dashboard/edit/
-- /en/widgets/working-time/2026/1
-- /en/widgets/working-time/2026/12
-- /en/widgets/working-time/2026/53
-- /en/widgets/working-time/2027/1
-- /en/widgets/working-time/2025/52
-- /en/widgets/working-time/2024/0
-- /en/widgets/working-time/2026/99
-- /en/widgets/working-time/2026/20
-- /de/widgets/working-time/2026/21
-- /en/widgets/working-time/0/1
-- /en/widgets/working-time/2026/x
INSERT INTO kimai2_user_preferences (user_id, name, value)
SELECT u.id, p.name, p.value FROM kimai2_users u, (
  SELECT 'timezone' AS name, 'America/New_York' AS value UNION SELECT 'first_weekday', 'sunday'
) p WHERE u.username = 'worker'
ON DUPLICATE KEY UPDATE value = p.value;
