mod members;
mod products;
mod projects;
mod time;
mod todos;

use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    cookie::CookieLayer,
    router::{RouterBuilder, RouterBuilderDiscoverExt, Slot, href, layout, module_router, page},
    runtime::RuntimeLayer,
    tailwind,
    view::{View, component, view},
};

use crate::components::{
    button::{ButtonSize, ButtonVariant, button_variants},
    card::{card, card_content, card_description, card_header, card_title},
};

/// Stylesheets for the weights of Noto Sans JP, from Fontsource.
///
/// They split the font by character, so a page downloads only the parts it uses. Topcoat's
/// `fontsource_font!` would load all Japanese characters as one file of about 1 MB per
/// weight, which also lacks variants common in names, such as 髙 and 﨑.
const FONT_STYLESHEETS: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/@fontsource/noto-sans-jp@6.0.0/400.css",
    "https://cdn.jsdelivr.net/npm/@fontsource/noto-sans-jp@6.0.0/700.css",
];

/// Builds the application's router.
pub fn router() -> RouterBuilder {
    // The pages and layouts of this module and its submodules, with paths derived
    // from the module tree.
    module_router!()
        // The runtime's procedures and shards, which have no place in the module tree.
        .discover()
        .assets(AssetBundle::load().unwrap())
        // Holds the current user.
        .layer(CookieLayer::new())
        // Lets the browser runtime rerun pages; register it after other layers.
        .layer(RuntimeLayer::new())
}

#[layout]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="ja">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"time-tracker"</title>
                <link rel="stylesheet" href=(tailwind::stylesheet!())>
                for href in FONT_STYLESHEETS {
                    <link rel="stylesheet" href=(href)>
                }
                topcoat::runtime::script()
                topcoat::dev::script()
            </head>
            <body>(slot)</body>
        </html>
    })
}

#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <main class="mx-auto max-w-2xl px-4 py-16">
            card(
                card_header(
                    card_title("工数管理")
                    card_description(
                        "個人の工数を、プロダクトとプロジェクトごとに記録します。"
                    )
                )
                card_content(
                    // Links styled like buttons, with the button component's classes.
                    <div class="flex flex-wrap gap-2">
                        <a
                            class=(button_variants(
                                ButtonVariant::Primary,
                                ButtonSize::Md,
                            ))
                            href=(href!(time::page))
                        >
                            "工数を入力"
                        </a>
                        <a
                            class=(button_variants(
                                ButtonVariant::Outline,
                                ButtonSize::Md,
                            ))
                            href=(href!(projects::page))
                        >
                            "プロジェクト"
                        </a>
                        <a
                            class=(button_variants(
                                ButtonVariant::Outline,
                                ButtonSize::Md,
                            ))
                            href=(href!(products::page))
                        >
                            "プロダクト"
                        </a>
                        <a
                            class=(button_variants(
                                ButtonVariant::Outline,
                                ButtonSize::Md,
                            ))
                            href=(href!(members::page))
                        >
                            "メンバー"
                        </a>
                        <a
                            class=(button_variants(ButtonVariant::Ghost, ButtonSize::Md))
                            href=(href!(todos::page))
                        >
                            "Todo example"
                        </a>
                    </div>
                )
            )
        </main>
    })
}

/// Links between the time, project, product, and member pages.
#[component]
async fn site_nav(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <nav class="mb-6 flex gap-4 text-sm">
            <a class="underline underline-offset-4" href=(href!(time::page))>
                "工数入力"
            </a>
            <a class="underline underline-offset-4" href=(href!(projects::page))>
                "プロジェクト"
            </a>
            <a class="underline underline-offset-4" href=(href!(products::page))>
                "プロダクト"
            </a>
            <a class="underline underline-offset-4" href=(href!(members::page))>
                "メンバー"
            </a>
        </nav>
    })
}
