-- A stored dashboard with options.
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT id, 'dashboard', 'default', '[{"id":"PaginatedWorkingTimeChart","options":{"type":"line","text":"a\/b \u00fc"}},{"id":"DurationWeek","options":[]}]'
FROM kimai2_users WHERE username = 'lead';
