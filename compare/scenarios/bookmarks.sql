-- Selected columns, and a stored search with a field that does not exist.
-- /en/timesheet/
-- /en/timesheet/page/2
-- /en/timesheet/?performSearch=1
-- /en/timesheet/?size=20
INSERT INTO kimai2_bookmarks (user_id, type, name, content)
SELECT u.id, b.type, b.name, b.content FROM kimai2_users u, (
  SELECT 'columns' AS type, 'timesheet' AS name,
    '{"date":true,"description":true,"tags":true,"rate":true,"hourlyRate":true,"starttime":false}' AS content
  UNION SELECT 'search-default', 'MyTimesListing',
    '{"searchTerm":"long","customers":["1"],"state":"1","size":"25","order":"ASC","orderBy":"duration","old":"x"}'
) b WHERE u.username IN ('worker', 'lead');
