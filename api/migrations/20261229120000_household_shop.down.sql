DROP TRIGGER shopping_purchase ON shopping_list_item;
DROP FUNCTION record_purchase();
DROP TABLE purchase, shopping_source;
ALTER TABLE shopping_list_item DROP COLUMN request_id, DROP COLUMN wake_once;
ALTER TABLE shopping_item DROP COLUMN ingredient_id;
ALTER TABLE shopping_list DROP COLUMN is_current;
