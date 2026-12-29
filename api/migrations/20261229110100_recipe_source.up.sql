ALTER TABLE recipe ADD COLUMN source_url TEXT CHECK (source_url ~* '^https?://[^[:space:]]+$');
