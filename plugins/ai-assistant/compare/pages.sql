-- The settings of the assistant, and its item in the menu.
-- signs in
-- /en/admin/ai_settings
-- /admin/ai_settings
-- /en/dashboard/
-- /de/about
DELETE FROM kimai2_configuration WHERE name = 'ai.openai_api_key';
INSERT INTO kimai2_configuration (name, value) VALUES ('ai.openai_api_key', 'sk-1234567');
