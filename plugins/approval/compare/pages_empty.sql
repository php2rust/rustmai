-- Without any setting or week.
-- signs in
-- /en/approval/week_by_user
-- /en/approval/week_by_user?user=2&date=2026-04-06
-- /en/approval/to_approve
-- /en/approval/overtime_by_user
-- /en/approval/overtime_by_all
-- /en/approval/settings
-- /de/approval/settings
-- /en/approval/settings_workday_history
-- /en/approval/settings_overtime
DELETE FROM kimai2_ext_approval_history;
DELETE FROM kimai2_ext_approval;
DELETE FROM kimai2_ext_approval_workday_history;
DELETE FROM kimai2_ext_approval_overtime_history;
DELETE FROM kimai2_configuration WHERE name LIKE 'approval.%';
