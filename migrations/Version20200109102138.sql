DELETE from kimai2_configuration WHERE name = "theme.select_type";
DELETE from kimai2_roles_permissions WHERE permission = "delete_other_profile";
DELETE from kimai2_roles_permissions WHERE permission = "delete_own_profile";
CREATE TABLE kimai2_customers_comments (id INT AUTO_INCREMENT NOT NULL, customer_id INT NOT NULL, created_by_id INT NOT NULL, message LONGTEXT NOT NULL, created_at DATETIME NOT NULL, pinned TINYINT(1) DEFAULT 0 NOT NULL, INDEX IDX_A5B142D99395C3F3 (customer_id), INDEX IDX_A5B142D9B03A8386 (created_by_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
CREATE TABLE kimai2_projects_comments (id INT AUTO_INCREMENT NOT NULL, project_id INT NOT NULL, created_by_id INT NOT NULL, message LONGTEXT NOT NULL, created_at DATETIME NOT NULL, pinned TINYINT(1) DEFAULT 0 NOT NULL, INDEX IDX_29A23638166D1F9C (project_id), INDEX IDX_29A23638B03A8386 (created_by_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB;
ALTER TABLE kimai2_customers_comments ADD CONSTRAINT FK_A5B142D99395C3F3 FOREIGN KEY (customer_id) REFERENCES kimai2_customers (id) ON DELETE CASCADE;
ALTER TABLE kimai2_customers_comments ADD CONSTRAINT FK_A5B142D9B03A8386 FOREIGN KEY (created_by_id) REFERENCES kimai2_users (id) ON DELETE CASCADE;
ALTER TABLE kimai2_projects_comments ADD CONSTRAINT FK_29A23638166D1F9C FOREIGN KEY (project_id) REFERENCES kimai2_projects (id) ON DELETE CASCADE;
ALTER TABLE kimai2_projects_comments ADD CONSTRAINT FK_29A23638B03A8386 FOREIGN KEY (created_by_id) REFERENCES kimai2_users (id) ON DELETE CASCADE;
