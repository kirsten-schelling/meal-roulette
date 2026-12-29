ALTER TABLE shopping_list ADD COLUMN is_current boolean NOT NULL DEFAULT false;
CREATE UNIQUE INDEX uq_current_shop ON shopping_list (household_id) WHERE is_current;
ALTER TABLE shopping_item ADD COLUMN ingredient_id uuid REFERENCES ingredient(id) ON DELETE SET NULL;
ALTER TABLE shopping_list_item ADD COLUMN request_id uuid DEFAULT uuidv7(), ADD COLUMN wake_once boolean NOT NULL DEFAULT false;

INSERT INTO shopping_list (household_id, is_current, name)
SELECT id, true, 'Shopping' FROM household;

-- Copy the last shop without changing any historical plan or inferring purchase dates.
INSERT INTO shopping_list_item (shopping_list_id, ingredient_id, shopping_item_id, unit_id, qty, note, is_purchased, added_by_hand)
SELECT current_list.id, line.ingredient_id, line.shopping_item_id, line.unit_id, line.qty, line.note, line.is_purchased, true
FROM shopping_list current_list
JOIN LATERAL (
    SELECT l.id FROM shopping_list l JOIN meal_plan p ON l.meal_plan_id = p.id
    WHERE l.household_id = current_list.household_id AND p.archived_at IS NULL
    ORDER BY p.created_at DESC LIMIT 1
) previous ON true
JOIN shopping_list_item line ON line.shopping_list_id = previous.id
WHERE current_list.is_current AND NOT line.is_cleared;

CREATE TABLE shopping_source (
    line_id uuid NOT NULL REFERENCES shopping_list_item(id) ON DELETE CASCADE,
    plan_id uuid,
    recipe_id uuid NOT NULL,
    title text NOT NULL,
    qty numeric,
    unit_id uuid,
    fulfilled boolean NOT NULL DEFAULT false,
    UNIQUE NULLS NOT DISTINCT (line_id, plan_id, recipe_id)
);

CREATE TABLE purchase (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    household_id uuid NOT NULL REFERENCES household(id) ON DELETE CASCADE,
    line_id uuid NOT NULL,
    ingredient_id uuid,
    shopping_item_id uuid,
    bought_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX purchase_by_line ON purchase(line_id, bought_at DESC);

CREATE FUNCTION record_purchase() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.is_purchased THEN
        INSERT INTO purchase (household_id, line_id, ingredient_id, shopping_item_id)
        SELECT household_id, NEW.id, NEW.ingredient_id, NEW.shopping_item_id
        FROM shopping_list WHERE id = NEW.shopping_list_id;
    ELSIF NOT OLD.is_cleared AND OLD.request_id IS NOT DISTINCT FROM NEW.request_id THEN
        DELETE FROM purchase WHERE id = (
            SELECT id FROM purchase WHERE line_id = NEW.id ORDER BY bought_at DESC LIMIT 1
        );
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER shopping_purchase AFTER UPDATE OF is_purchased ON shopping_list_item
FOR EACH ROW WHEN (OLD.is_purchased IS DISTINCT FROM NEW.is_purchased)
EXECUTE FUNCTION record_purchase();
