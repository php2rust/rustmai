SELECT
    h.*,
    s.name AS status,
    COALESCE(NULLIF(u.alias, ''), u.username) AS username
FROM kimai2_ext_approval ap
INNER JOIN kimai2_ext_approval_history h ON h.approval_id = ap.id
INNER JOIN kimai2_ext_approval_status s ON s.id = h.status_id
INNER JOIN kimai2_users u ON u.id = h.user_id
WHERE ap.user_id = ? AND ap.start_date = ?
ORDER BY
    (SELECT MIN(f.date) FROM kimai2_ext_approval_history f WHERE f.approval_id = ap.id),
    ap.id,
    h.id
