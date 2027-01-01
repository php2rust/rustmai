SELECT DATE_FORMAT(record.date_tz, '%Y-%m') AS month, SUM(record.duration) AS seconds
FROM kimai2_timesheet record
INNER JOIN kimai2_activities activity ON activity.id = record.activity_id
WHERE record.project_id = :project
    AND LOWER(activity.name) <> :excluded
    AND record.date_tz >= :from
    AND record.end_time IS NOT NULL
GROUP BY month
