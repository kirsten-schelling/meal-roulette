use crate::server::api::shopping_list::current_shop;
pub use crate::server::api::shopping_list::{
    add_covered_item, add_list_line, buy_again, clear_bought_items, include_in_shop,
    remove_custom_item, set_item_purchased, set_line_category, shop_preview, sleep_ingredients,
    wake_ingredient,
};
use dioxus::prelude::*;
use domain::shopping_list::ShoppingListDetail;
pub fn use_get_shopping_list() -> Resource<Result<ShoppingListDetail, ServerFnError>> {
    use_resource(current_shop)
}
