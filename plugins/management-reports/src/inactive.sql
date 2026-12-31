SELECT c.id, c.name, MAX(t.date_tz) AS last_entry
FROM kimai2_customers c
LEFT JOIN kimai2_projects p ON p.customer_id = c.id
LEFT JOIN kimai2_timesheet t ON t.project_id = p.id AND t.end_time IS NOT NULL
WHERE c.visible = 1
GROUP BY c.id, c.name
HAVING last_entry IS NULL OR last_entry <= ?
