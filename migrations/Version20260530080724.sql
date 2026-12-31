ALTER TABLE kimai2_users ADD signature_date DATETIME DEFAULT NULL COMMENT '(DC2Type:datetime_immutable)';
CREATE INDEX lifetime_idx ON kimai2_sessions (lifetime);
