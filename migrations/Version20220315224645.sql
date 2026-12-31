DELETE from kimai2_configuration WHERE `name` = "defaults.timesheet.billable";
ALTER TABLE kimai2_activities ADD billable TINYINT(1) DEFAULT 1 NOT NULL;
ALTER TABLE kimai2_projects ADD billable TINYINT(1) DEFAULT 1 NOT NULL;
ALTER TABLE kimai2_customers ADD billable TINYINT(1) DEFAULT 1 NOT NULL;
