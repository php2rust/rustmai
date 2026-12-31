-- The table of Doctrine Migrations 1: only the time of each version.
UPDATE migration_versions SET version = SUBSTRING(version, 27);
ALTER TABLE migration_versions DROP COLUMN executed_at, DROP COLUMN execution_time, MODIFY version VARCHAR(255) NOT NULL;
