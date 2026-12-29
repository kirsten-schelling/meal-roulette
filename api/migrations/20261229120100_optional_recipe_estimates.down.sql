-- Refuse rollback until unknown estimates have been supplied, preserving the original data.
ALTER TABLE recipe
    DROP CONSTRAINT chk_recipe_difficulty_range,
    DROP CONSTRAINT chk_recipe_time_mins_nonnegative,
    ADD CONSTRAINT chk_recipe_difficulty_range CHECK (difficulty BETWEEN 1 AND 5),
    ADD CONSTRAINT chk_recipe_time_mins_positive CHECK (time_mins > 0);

COMMENT ON COLUMN recipe.difficulty IS NULL;
COMMENT ON COLUMN recipe.time_mins IS NULL;
