CREATE TABLE recipe_draft (
    id UUID DEFAULT uuidv7() CONSTRAINT pk_recipe_draft PRIMARY KEY,
    household_id UUID NOT NULL REFERENCES household(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    revision INTEGER NOT NULL DEFAULT 1,
    content JSONB NOT NULL
);
CREATE TRIGGER recipe_draft_set_updated_at BEFORE UPDATE ON recipe_draft
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
