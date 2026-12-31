mod auth;
mod export;
mod login;
mod members;
mod products;
mod projects;
mod registration;
mod time;

use std::{net::IpAddr, time::Duration};

use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    cookie::{CookieLayer, Key},
    metadata::Metadata,
    router::{
        Body, HrefTarget, IpNet, Method, Next, RouterBuilder, RouterBuilderDiscoverExt, Slot,
        TrustedProxies, endpoint,
        error::{SeeOther, see_other, unauthorized},
        href, layer, layout, module_router,
        request::{method, uri},
        response::Response,
        route,
    },
    runtime::RuntimeLayer,
    session::SessionLifetime,
    tailwind,
    view::{Child, View, attributes, class, component, view},
};

use crate::components::button::{ButtonSize, ButtonVariant, button, button_variants};
use crate::features::current_user::{CurrentUser, current_user, identify};
use crate::features::entra::Entra;
use crate::features::export::can_export;
use crate::telemetry::{ASSETS, RequestLogLayer};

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
/// would log the wrong client addresses. Also panics if only some of the `ENTRA_*` variables
/// are set, because running without sign-in would let anyone in.
pub fn router() -> RouterBuilder {
    let proxies = std::env::var("TRUSTED_PROXIES").unwrap_or_default();
    let proxies = trusted_proxies(&proxies)
        .unwrap_or_else(|problem| panic!("invalid TRUSTED_PROXIES: {problem}"));

    let entra = Entra::from_env()
        .unwrap_or_else(|problem| panic!("invalid configuration of Microsoft Entra ID: {problem}"));

    // The pages and layouts of this module and its submodules, with paths derived
    // from the module tree.
    module_router!()
        // The runtime's procedures and shards, which have no place in the module tree.
        .discover()
        .assets(AssetBundle::load().unwrap())
        .trusted_proxies(proxies)
        .with(entra)
        // Encrypts the cookie of a sign-in that is under way. A restart only interrupts those.
        .with(Key::generate())
        // About a working day. Whoever is removed from the tenant stays signed in this long.
        .with(SessionLifetime(Duration::from_hours(12)))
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

/// Turns away every request until someone is signed in or picked on the login page, including
/// the ones to procedures, shards, and routes. Only the login page, the sign-in routes, and the
/// assets are open.
///
/// It is inside the [`CookieLayer`], which is registered on the same path later.
#[layer]
async fn require_user(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let path = endpoint(cx).path().as_str();
    let open = path == LOGIN
        || [LOGIN_ROUTES, AUTH_ROUTES, ASSETS]
            .iter()
            .any(|start| path.starts_with(start));
    if open {
        return next.run(cx, body).await;
    }
    if let Some(member) = identify(cx).await? {
        return next.run(&cx.with(CurrentUser(member)), body).await;
    }
    if *method(cx) != Method::GET {
        return Err(unauthorized().into());
    }
    Err(see_other(login::before(cx, uri(cx))).into())
}

/// The path of the login page, and the start of the paths of its routes.
const LOGIN: &str = "/login";
const LOGIN_ROUTES: &str = "/login/";

/// The start of the paths of the routes in `auth`.
const AUTH_ROUTES: &str = "/auth/";

#[layout(with(Metadata::new().title("工数管理")))]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="ja">
            <head>
                topcoat::metadata::tags()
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

/// The start page is the time page, where the daily work happens.
#[route(GET)]
async fn home(cx: &Cx) -> Result<SeeOther> {
    Ok(see_other(href!(time::page).resolve(cx)))
}

/// Everything around the contents of a page: the current user, the menu, and the heading.
///
/// `wide` lets the page use more of a large screen. The login page is the only one without it.
#[component]
async fn page_shell(
    cx: &Cx,
    title: &'static str,
    #[default] wide: bool,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let user = current_user(cx)?;
    let signs_in = Entra::get(cx).is_some();
    let width = if wide { "max-w-400" } else { "max-w-5xl" };
    Ok(view! {
        <div class=(class!("mx-auto px-4 pb-16", width))>
            <header class="mb-8">
                <div class="flex flex-wrap items-center justify-end gap-x-4 py-2">
                    <p>
                        <span class="sr-only">"操作中のユーザー: "</span>
                        <span class="font-bold">(&user.name)</span>
                    </p>
                    if signs_in {
                        <form method="post" action=(href!(auth::logout))>
                            button(
                                variant: ButtonVariant::Outline,
                                size: ButtonSize::Sm,
                                attrs: attributes! { type="submit" },
                                "サインアウト"
                            )
                        </form>
                    } else {
                        <a
                            class=(button_variants(ButtonVariant::Outline, ButtonSize::Sm))
                            href=(href!(login::page))
                        >
                            "切り替える"
                        </a>
                    }
                </div>
                <nav
                    class="flex flex-wrap justify-between gap-x-8 border-b border-border"
                    aria-label="メインメニュー"
                >
                    menu(
                        label: "日常の仕事",
                        pages: if can_export(user) { DAILY_WITH_EXPORT } else { DAILY }
                    )
                    menu(label: "登録", pages: REGISTRATION)
                </nav>
            </header>
            <main>
                <h1>(title)</h1>
                (child)
            </main>
        </div>
    })
}

/// Pages in the menu with their labels.
type Pages = &'static [(&'static str, &'static (dyn HrefTarget + Sync))];

/// The pages for the work of every day.
const DAILY: Pages = &[("工数入力", &time::page)];
const DAILY_WITH_EXPORT: Pages = &[("工数入力", &time::page), ("集計と出力", &export::page)];

/// The pages for what time is recorded against, and who records it.
const REGISTRATION: Pages = &[
    ("プロジェクト", &projects::page),
    ("プロダクト", &products::page),
    ("メンバー", &members::page),
];

/// One part of the menu, which marks the current page.
#[component]
async fn menu(cx: &Cx, label: &'static str, pages: Pages) -> Result<impl View> {
    Ok(view! {
        <ul class="flex flex-wrap" aria-label=(label)>
            for (label, target) in pages {
                let link = href!(*target);
                let current = link.is_current(cx);
                <li>
                    <a
                        class="flex min-h-14 items-center border-b-4 border-transparent \
                            px-4 pt-1 text-dns-16N-130 focus-indicator \
                            hover:border-foreground hover:bg-muted \
                            aria-[current=page]:border-primary \
                            aria-[current=page]:font-bold \
                            aria-[current=page]:text-primary-hover"
                        aria-current=(current.then_some("page"))
                        href=(link)
                    >
                        (*label)
                    </a>
                </li>
            }
        </ul>
    })
}
