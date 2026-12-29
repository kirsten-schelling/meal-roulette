use crate::components::layout::{MobileNav, NavEntry, Sidebar, UpdateBanner};
use crate::components::toast_master::ToastMaster;
use crate::components::ui::IconName;
use crate::hooks::use_app_update::provide_app_update;
use crate::router::Route;
use dioxus::prelude::*;

#[component]
pub fn AppLayout() -> Element {
    provide_app_update();
    let route = use_route::<Route>();
    let navigator = use_navigator();
    let landing = matches!(route, Route::Home {});
    use_effect(move || {
        if landing {
            spawn(async move {
                if let Ok(mobile) = document::eval(
                    "return location.pathname === '/' && matchMedia('(max-width: 720px)').matches",
                )
                .await
                {
                    if mobile.as_bool() == Some(true) {
                        navigator.replace(Route::ShoppingList {});
                    }
                }
            });
        }
    });

    let primary = vec![
        NavEntry {
            icon: IconName::Checklist,
            label: "Shop",
            to: Route::ShoppingList {},
        },
        NavEntry {
            icon: IconName::ChefHat,
            label: "Recipes",
            to: Route::Recipes {},
        },
        NavEntry {
            icon: IconName::CalendarWeek,
            label: "Week",
            to: Route::PlannedMeals {},
        },
        NavEntry {
            icon: IconName::Dice,
            label: "Roll",
            to: Route::Roll {},
        },
    ];
    let manage = vec![
        NavEntry {
            icon: IconName::History,
            label: "Cooking log",
            to: Route::CookingLog {},
        },
        NavEntry {
            icon: IconName::Carrot,
            label: "Library",
            to: Route::Library {
                manage: String::new(),
            },
        },
        NavEntry {
            icon: IconName::Archive,
            label: "History",
            to: Route::History {},
        },
        NavEntry {
            icon: IconName::Edit,
            label: "Feedback",
            to: Route::Feedback {},
        },
    ];

    let page = match &route {
        Route::Home {} => "Home",
        Route::RecipePage { .. } => "Recipe",
        Route::PlanShoppingList { .. } => "Shopping list for week",
        Route::PlanDetail { .. } => "Planned meals",
        Route::Pantry {} => "Pantry",
        Route::Showcase {} => "Component showcase",
        _ => primary
            .iter()
            .chain(&manage)
            .find(|entry| entry.active(&route))
            .map_or("Meal Roulette", |entry| entry.label),
    };

    rsx! {
        document::Title { "{page} · Meal Roulette" }
        div { class: "mr-scope mr-shell",
            ToastMaster {
                a { class: "mr-skip", href: "#mr-content", "Skip to content" }
                Sidebar { primary: primary.clone(), manage: manage.clone() }
                MobileNav { primary, manage }
                main { class: "mr-main", id: "mr-content", tabindex: "-1",
                    UpdateBanner {}
                    div { class: "mr-main__inner", Outlet::<Route> {} }
                }
            }
        }
    }
}
