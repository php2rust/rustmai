ALTER TABLE kimai2_activities ADD created_at DATETIME DEFAULT NULL COMMENT '(DC2Type:datetime_immutable)';
ALTER TABLE kimai2_customers ADD created_at DATETIME DEFAULT NULL COMMENT '(DC2Type:datetime_immutable)';
ALTER TABLE kimai2_projects ADD created_at DATETIME DEFAULT NULL COMMENT '(DC2Type:datetime_immutable)';
ALTER TABLE kimai2_timesheet ADD break INT DEFAULT NULL;
