ALTER TABLE kimai_kanban_checklist_items ADD parent_id INT DEFAULT NULL;
ALTER TABLE kimai_kanban_checklist_items ADD CONSTRAINT FK_KANBAN_CHECKLIST_PARENT FOREIGN KEY (parent_id) REFERENCES kimai_kanban_checklist_items (id) ON DELETE CASCADE;
CREATE INDEX IDX_KANBAN_CHECKLIST_PARENT ON kimai_kanban_checklist_items (parent_id);
