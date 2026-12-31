-- The templates for the form.
DELETE FROM kimai2_export_templates;
INSERT INTO kimai2_export_templates (id, title, renderer, language, columns, options) VALUES
  (901, 'All options', 'pdf', 'de_AT', '["user.name","rate","date","customer.name"]',
   '{"separator":";","name":"Hours","summary_columns":"rate,duration","font":"freesans","pageSize":"A5","orientation":"landscape","user_access":true}'),
  (902, 'Table', 'csv', NULL, '["date"]', '{}'),
  (903, 'Unknown', 'docx', 'xx', '["date","unknown"]', '{"font":"comic","pageSize":7}');
