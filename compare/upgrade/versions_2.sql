-- The table of Doctrine Migrations 2: a short name, and the time of the migration.
UPDATE migration_versions SET version = SUBSTRING(version, 27);
ALTER TABLE migration_versions DROP COLUMN execution_time, MODIFY version VARCHAR(14) NOT NULL, MODIFY executed_at DATETIME NOT NULL;
