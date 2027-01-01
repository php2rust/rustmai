UPDATE kimai2_oauth_refresh_tokens SET access_token_id = NULL;
UPDATE kimai2_oauth_refresh_tokens SET revoked_at = COALESCE(revoked_at, NOW()) WHERE revoked_at IS NULL;
DELETE FROM kimai2_access_token WHERE name LIKE 'oauth:%';
CREATE TABLE kimai2_oauth_access_tokens (id INT AUTO_INCREMENT NOT NULL, client_id INT NOT NULL, user_id INT NOT NULL, token VARCHAR(100) NOT NULL, scope VARCHAR(255) DEFAULT NULL, last_usage DATETIME DEFAULT NULL COMMENT '(DC2Type:datetime_immutable)', expires_at DATETIME NOT NULL COMMENT '(DC2Type:datetime_immutable)', created_at DATETIME NOT NULL COMMENT '(DC2Type:datetime_immutable)', UNIQUE INDEX UNIQ_OAUTH_AT_TOKEN (token), INDEX IDX_OAUTH_AT_CLIENT (client_id), INDEX IDX_OAUTH_AT_USER (user_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
ALTER TABLE kimai2_oauth_access_tokens ADD CONSTRAINT FK_OAUTH_AT_CLIENT FOREIGN KEY (client_id) REFERENCES kimai2_oauth_clients (id) ON DELETE CASCADE;
ALTER TABLE kimai2_oauth_access_tokens ADD CONSTRAINT FK_OAUTH_AT_USER FOREIGN KEY (user_id) REFERENCES kimai2_users (id) ON DELETE CASCADE;
ALTER TABLE kimai2_oauth_refresh_tokens DROP FOREIGN KEY FK_A65F90DFB6A2DD68;
ALTER TABLE kimai2_oauth_refresh_tokens ADD CONSTRAINT FK_OAUTH_RT_OAUTH_AT FOREIGN KEY (access_token_id) REFERENCES kimai2_oauth_access_tokens (id) ON DELETE SET NULL;
