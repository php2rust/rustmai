CREATE TABLE kimai2_ext_drehzettel_signature (id INT AUTO_INCREMENT NOT NULL, user_id INT NOT NULL, mime VARCHAR(32) NOT NULL, data LONGTEXT NOT NULL, UNIQUE INDEX uniq_drehzettel_signature_user (user_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
ALTER TABLE kimai2_ext_drehzettel_signature ADD CONSTRAINT FK_DREHZETTEL_SIGNATURE_USER FOREIGN KEY (user_id) REFERENCES kimai2_users (id) ON DELETE CASCADE;
ALTER TABLE kimai2_ext_drehzettel_engagement ADD pdf_options JSON DEFAULT NULL COMMENT '(DC2Type:json)';
