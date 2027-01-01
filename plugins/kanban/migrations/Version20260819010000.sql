ALTER TABLE kimai_kanban_lists ADD color VARCHAR(7) DEFAULT NULL;
ALTER TABLE kimai_kanban_tasks DROP COLUMN color;
