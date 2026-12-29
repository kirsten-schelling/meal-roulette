use domain::recipe::RecipeOverview;
use std::collections::HashSet;
use uuid::Uuid;

/// The shown recipes that are ticked, in the order they are shown.
pub fn ticked(shown: &[RecipeOverview], selection: &HashSet<Uuid>) -> Vec<RecipeOverview> {
    shown
        .iter()
        .filter(|o| selection.contains(&o.recipe.id))
        .cloned()
        .collect()
}

/// The table rows of the ticked recipes.
pub fn rows_of(shown: &[RecipeOverview], selection: &HashSet<Uuid>) -> Vec<usize> {
    shown
        .iter()
        .enumerate()
        .filter(|(_, o)| selection.contains(&o.recipe.id))
        .map(|(i, _)| i)
        .collect()
}

/// The recipes at the table rows `rows`, as a selection.
pub fn ids_at(shown: &[RecipeOverview], rows: &[usize]) -> HashSet<Uuid> {
    rows.iter().map(|&i| shown[i].recipe.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::recipe::Recipe;

    fn shown(titles: &[&str]) -> Vec<RecipeOverview> {
        titles
            .iter()
            .enumerate()
            .map(|(i, title)| RecipeOverview {
                source_url: None,
                ingredient_names: Vec::new(),
                last_cooked: None,
                recipe: Recipe {
                    id: Uuid::from_u128(i as u128 + 1),
                    household_id: None,
                    title: title.to_string(),
                    difficulty: 2,
                    time_mins: 20,
                    servings: 2,
                    healthiness: None,
                    min_gap_weeks: None,
                    max_gap_weeks: None,
                    main_protein_id: None,
                    cuisine_id: None,
                    created_at: time::OffsetDateTime::UNIX_EPOCH,
                    updated_at: time::OffsetDateTime::UNIX_EPOCH,
                },
                cuisine: None,
                protein: None,
                tags: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn ticked_recipes_come_in_the_order_shown() {
        let list = shown(&["Pasta", "Stew", "Curry"]);
        let selection = HashSet::from([list[2].recipe.id, list[0].recipe.id]);

        let titles: Vec<String> = ticked(&list, &selection)
            .into_iter()
            .map(|o| o.recipe.title)
            .collect();

        assert_eq!(titles, ["Pasta", "Curry"]);
        assert!(ticked(&list, &HashSet::new()).is_empty());
    }

    #[test]
    fn table_rows_and_ids_match_each_other() {
        let list = shown(&["Pasta", "Stew", "Curry"]);

        assert_eq!(rows_of(&list, &HashSet::from([list[1].recipe.id])), vec![1]);
        assert_eq!(
            ids_at(&list, &[0, 2]),
            HashSet::from([list[0].recipe.id, list[2].recipe.id])
        );
        let selection = HashSet::from([list[0].recipe.id, list[1].recipe.id]);
        assert_eq!(ids_at(&list, &rows_of(&list, &selection)), selection);
    }
}
