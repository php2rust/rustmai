SELECT description, project_id, activity_id, MAX(start_time) AS last_used
FROM kimai2_timesheet
WHERE user = ? AND start_time >= ? AND description IS NOT NULL AND description <> ''
GROUP BY description, project_id, activity_id
ORDER BY last_used DESC
LIMIT 50
