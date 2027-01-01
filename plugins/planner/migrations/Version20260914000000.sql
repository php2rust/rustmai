ALTER TABLE kimai2_planned_activities ADD recurrence_group VARCHAR(64) DEFAULT NULL;
CREATE INDEX IDX_PLANNED_ACTIVITY_RECURRENCE ON kimai2_planned_activities (recurrence_group);
