SELECT ap.id, ap.user_id, ap.start_date, ap.end_date, ap.expected_duration, ap.actual_duration,
    IF(u.alias IS NULL OR u.alias IN ('', '0'), u.username, u.alias) AS name, s.name AS status
FROM kimai2_ext_approval ap
INNER JOIN kimai2_users u ON u.id = ap.user_id
INNER JOIN kimai2_ext_approval_history h
    ON h.id = (SELECT MAX(o.id) FROM kimai2_ext_approval_history o WHERE o.approval_id = ap.id)
INNER JOIN kimai2_ext_approval_status s ON s.id = h.status_id
