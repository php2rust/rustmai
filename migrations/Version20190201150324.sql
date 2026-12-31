ALTER TABLE kimai2_timesheet ADD timezone VARCHAR(64) NOT NULL;
UPDATE kimai2_timesheet SET timezone = 'UTC';
