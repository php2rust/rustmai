SELECT task.*, list.title AS list_title, list.board_id,
    (SELECT COUNT(*) FROM kimai_kanban_checklist_items item WHERE item.task_id = task.id) AS total,
    (SELECT COUNT(*) FROM kimai_kanban_checklist_items item WHERE item.task_id = task.id AND item.is_checked = 1) AS done,
    (
        SELECT SUM(
            IF(
                record.end_time IS NULL,
                TIMESTAMPDIFF(SECOND, record.start_time, UTC_TIMESTAMP()),
                COALESCE(record.duration, TIMESTAMPDIFF(SECOND, record.start_time, record.end_time) - COALESCE(record.break, 0))
            )
        )
        FROM kimai_kanban_task_timesheets link
        INNER JOIN kimai2_timesheet record ON record.id = link.timesheet_id
        WHERE link.task_id = task.id
    ) AS worked
FROM kimai_kanban_tasks task
INNER JOIN kimai_kanban_lists list ON list.id = task.list_id
