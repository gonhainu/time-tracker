mod members;
mod products;
mod projects;
mod time;

use std::net::IpAddr;

use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    cookie::CookieLayer,
    router::{
        IpNet, RouterBuilder, RouterBuilderDiscoverExt, Slot, TrustedProxies, href, layout,
        module_router, page, request::uri,
    },
    runtime::RuntimeLayer,
    tailwind,
    view::{View, component, view},
};

use crate::components::{
    button::{ButtonSize, ButtonVariant, button_variants},
    card::{card, card_content, card_description, card_header, card_title},
};
use crate::telemetry::RequestLogLayer;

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
///
/// # Panics
///
/// Panics if the `TRUSTED_PROXIES` environment variable is not a list of proxies. Ignoring it
/// would log the wrong client addresses.
pub fn router() -> RouterBuilder {
    let proxies = std::env::var("TRUSTED_PROXIES").unwrap_or_default();
    let proxies = trusted_proxies(&proxies)
        .unwrap_or_else(|problem| panic!("invalid TRUSTED_PROXIES: {problem}"));

    // The pages and layouts of this module and its submodules, with paths derived
    // from the module tree.
    module_router!()
        // The runtime's procedures and shards, which have no place in the module tree.
        .discover()
        .assets(AssetBundle::load().unwrap())
        .trusted_proxies(proxies)
        // Holds the current user.
        .layer(CookieLayer::new())
        // Lets the browser runtime rerun pages; register it after the layers above.
        .layer(RuntimeLayer::new())
        // Logs every request. The layer registered last runs first, so this one also covers
        // the requests that the runtime layer answers itself.
        .layer(RequestLogLayer)
}

/// The reverse proxies whose `X-Forwarded-For` header is believed, from a comma-separated
/// list of addresses and networks in CIDR notation. Clients can send the header too, so an
/// empty list trusts nobody. The error says which entry is unusable.
pub fn trusted_proxies(list: &str) -> Result<TrustedProxies, String> {
    let mut proxies = TrustedProxies::new();
    for entry in list.split(',').map(str::trim) {
        if entry.is_empty() {
            continue;
        }
        // Parsed here, because `networks` panics on a string without naming the setting.
        let network = entry
            .parse::<IpNet>()
            .or_else(|_| entry.parse::<IpAddr>().map(IpNet::from))
            .map_err(|_| format!("`{entry}` is not an IP address or a CIDR network"))?;
        proxies = proxies.networks([network]);
    }
    Ok(proxies)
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
        <main class="mx-auto max-w-3xl px-4 py-16">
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
                    </div>
                )
            )
        </main>
    })
}

/// Links between the time, project, product, and member pages, marking the current one.
#[component]
async fn site_nav(cx: &Cx) -> Result<impl View> {
    let current = uri(cx).path();
    let links = [
        (href!(time::page).resolve(cx), "工数入力"),
        (href!(projects::page).resolve(cx), "プロジェクト"),
        (href!(products::page).resolve(cx), "プロダクト"),
        (href!(members::page).resolve(cx), "メンバー"),
    ];
    Ok(view! {
        <nav class="mb-10 border-b border-border" aria-label="メインメニュー">
            <ul class="flex flex-wrap">
                for (href, label) in links {
                    <li>
                        <a
                            class="flex min-h-14 items-center border-b-4 border-transparent \
                                px-4 pt-1 text-dns-16N-130 focus-indicator \
                                hover:border-foreground hover:bg-muted \
                                aria-[current=page]:border-primary \
                                aria-[current=page]:font-bold \
                                aria-[current=page]:text-primary-hover"
                            aria-current=((href == current).then_some("page"))
                            href=(&href)
                        >
                            (label)
                        </a>
                    </li>
                }
            </ul>
        </nav>
    })
}
