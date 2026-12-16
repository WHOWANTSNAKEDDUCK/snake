ALTER TABLE levels ADD COLUMN template_key TEXT;
CREATE UNIQUE INDEX levels_template_key ON levels(template_key);
