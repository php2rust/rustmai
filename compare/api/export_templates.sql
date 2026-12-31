-- A template to delete.
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'Table', 'xlsx', 'fr', '["date"]', '{}');
