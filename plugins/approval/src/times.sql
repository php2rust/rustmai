SELECT COALESCE(SUM(t.duration), 0) AS duration, t.description, DATE(t.date_tz) AS date,
    CONCAT(c.name, ' - ', p.name, ' - ', a.name) AS title
FROM kimai2_timesheet t
INNER JOIN kimai2_projects p ON p.id = t.project_id
INNER JOIN kimai2_customers c ON c.id = p.customer_id
INNER JOIN kimai2_activities a ON a.id = t.activity_id
WHERE t.end_time IS NOT NULL AND t.start_time BETWEEN ? AND ? AND t.user = ?
GROUP BY DATE(t.date_tz), t.project_id, t.activity_id, t.user, t.description
ORDER BY DATE(t.date_tz), t.project_id, t.activity_id
