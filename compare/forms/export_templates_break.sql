-- Records can have breaks.
INSERT INTO kimai2_configuration (name, value) VALUES ('timesheet.rules.break_time_active', '1');
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'Break', 'xlsx', 'fr', '["break_seconds","date"]', '{}');
