ALTER TABLE recipe
    DROP CONSTRAINT chk_recipe_difficulty_range,
    DROP CONSTRAINT chk_recipe_time_mins_positive,
    ADD CONSTRAINT chk_recipe_difficulty_range CHECK (difficulty BETWEEN 0 AND 5),
    ADD CONSTRAINT chk_recipe_time_mins_nonnegative CHECK (time_mins >= 0);

COMMENT ON COLUMN recipe.difficulty IS '0 means unrated, 1 through 5 are difficulty ratings.';
COMMENT ON COLUMN recipe.time_mins IS '0 means no duration supplied.';
