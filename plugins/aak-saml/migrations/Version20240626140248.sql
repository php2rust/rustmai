CREATE TABLE kimai2_aak_saml_claims_log (
  id INT AUTO_INCREMENT NOT NULL,
  saml_user_email VARCHAR(255) NOT NULL,
  login_success TINYINT(1) NOT NULL,
  logged_at DATETIME NOT NULL COMMENT '(DC2Type:datetime_immutable)',
  claims_hash VARCHAR(255) NOT NULL,
  claims JSON NOT NULL COMMENT '(DC2Type:json)',
  exceptionMessage VARCHAR(255) DEFAULT NULL,
  INDEX email_idx (saml_user_email),
  PRIMARY KEY(id)
) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
