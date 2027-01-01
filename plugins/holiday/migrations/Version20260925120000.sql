CREATE TABLE kimai2_ext_holiday_ics_token (user_id INT NOT NULL, token VARCHAR(48) NOT NULL, UNIQUE INDEX uniq_holiday_ics_token (token), PRIMARY KEY(user_id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
ALTER TABLE kimai2_ext_holiday_ics_token ADD CONSTRAINT FK_HOLIDAY_ICS_TOKEN_USER FOREIGN KEY (user_id) REFERENCES kimai2_users (id) ON DELETE CASCADE;
