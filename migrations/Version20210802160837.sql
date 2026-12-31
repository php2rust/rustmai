ALTER TABLE kimai2_timesheet CHANGE date_tz date_tz DATE NOT NULL;
CREATE INDEX IDX_4F60C6B1BDF467148D93D649 ON kimai2_timesheet (date_tz, user);
