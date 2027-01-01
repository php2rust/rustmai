UPDATE kimai2_planner_calendar_tokens SET token = SHA2(token, 256), hashed = 1 WHERE hashed = 0
