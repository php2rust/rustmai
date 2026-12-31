-- The contract, the holidays and the table that the example plugin adds.
-- /en/contract
-- /de/contract?user=2
-- /en/contract?user=3&date=2026-01-01
-- /en/profile/worker/contract
-- /en/dashboard/
REPLACE INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'work_contract_type', 'example' FROM kimai2_users WHERE username IN ('worker', 'boss');
REPLACE INTO kimai2_user_preferences (user_id, name, value) SELECT id, 'work_start_day', '2026-02-09' FROM kimai2_users WHERE username = 'boss';
