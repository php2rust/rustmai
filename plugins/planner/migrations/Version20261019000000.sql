ALTER TABLE kimai2_planned_activities ADD customer_id INT DEFAULT NULL, ADD project_id INT DEFAULT NULL, CHANGE title title VARCHAR(255) DEFAULT NULL;
ALTER TABLE kimai2_planned_activities ADD CONSTRAINT FK_PLANNED_ACTIVITY_CUSTOMER FOREIGN KEY (customer_id) REFERENCES kimai2_customers (id) ON DELETE CASCADE;
ALTER TABLE kimai2_planned_activities ADD CONSTRAINT FK_PLANNED_ACTIVITY_PROJECT FOREIGN KEY (project_id) REFERENCES kimai2_projects (id) ON DELETE CASCADE;
CREATE INDEX IDX_PLANNED_ACTIVITY_CUSTOMER ON kimai2_planned_activities (customer_id);
CREATE INDEX IDX_PLANNED_ACTIVITY_PROJECT ON kimai2_planned_activities (project_id);
