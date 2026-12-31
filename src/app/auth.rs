//! Signing in with Microsoft Entra ID and signing out. Without Entra ID configured, these
//! routes do not exist.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use topcoat::{
    Error, Result,
    context::Cx,
    cookie::{Cookies, SameSite, private_cookies, time::Duration},
    router::{
        Body, Method,
        content::Form,
        error::{RouterErrorExt, SeeOther, rewrite, see_other},
        href, query_params, route,
    },
};
use tracing::{error, warn};

use super::login::{self, SignInProblem};
use crate::features::entra::{Attempt, Entra, error_code};
use crate::features::member::Member;
use crate::features::session;

/// A sign-in that is under way, in a cookie that only the server can read.
#[derive(Serialize, Deserialize)]
struct Pending {
    attempt: Attempt,
    /// Where to go once signed in, as the login page got it.
    next: String,
}

const PENDING: &str = "sign_in";

/// The cookies for [`Pending`]. `Lax` still sends them when Microsoft sends the browser back,
/// because that is a plain navigation.
fn pending_cookies<'a>(cx: &'a Cx, entra: &Entra) -> impl Cookies + use<'a> {
    private_cookies(cx)
        .override_path("/auth")
        .override_http_only(true)
        .override_same_site(SameSite::Lax)
        .override_secure(entra.returns_over_https())
        .override_max_age(Duration::minutes(15))
}

/// Sends the browser to Microsoft.
#[route(POST "./start")]
pub async fn start(cx: &Cx, Form(form): Form<HashMap<String, String>>) -> Result<SeeOther> {
    let entra = Entra::get(cx).ok_or_not_found()?;
    let next = form.get("next").cloned().unwrap_or_default();
    match entra.begin().await {
        Ok((url, attempt)) => {
            let pending = Pending { attempt, next };
            let pending = serde_json::to_string(&pending)?;
            pending_cookies(cx, entra).add((PENDING, pending));
            Ok(see_other(url))
        }
        Err(error) => {
            error!(%error, "could not start a sign-in");
            Err(back_to_login(
                cx,
                &next,
                "Microsoftに接続できませんでした。時間をおいて、もう一度お試しください。",
            ))
        }
    }
}

/// What Microsoft adds to the address when it sends the browser back.
#[query_params]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Takes the browser back from Microsoft and signs the member in.
#[route(GET "./callback")]
pub async fn callback(cx: &Cx) -> Result<SeeOther> {
    let entra = Entra::get(cx).ok_or_not_found()?;
    let query = query_params::<CallbackQuery>(cx).ok_or_bad_request("invalid query")?;

    // Each attempt works once.
    let cookies = pending_cookies(cx, entra);
    let pending = cookies
        .get(PENDING)
        .and_then(|cookie| serde_json::from_str::<Pending>(cookie.value()).ok());
    cookies.remove((PENDING, ""));
    // Without this check, somebody could sign another person in to an account of their own.
    let pending = pending.filter(|pending| {
        query
            .state
            .as_deref()
            .is_some_and(|state| pending.attempt.started_with(state))
    });
    let Some(Pending { attempt, next }) = pending else {
        return Err(back_to_login(
            cx,
            "",
            "サインインの有効期限が切れました。もう一度お試しください。",
        ));
    };

    if let Some(refusal) = &query.error {
        let code = query.error_description.as_deref().and_then(error_code);
        warn!(refusal, code, "Microsoft did not sign the user in");
        let message = if refusal == "access_denied" {
            "サインインが取り消されたか、許可されませんでした。"
        } else {
            FAILED
        };
        return Err(back_to_login(cx, &next, message));
    }

    let user = match entra
        .finish(attempt, query.code.clone().unwrap_or_default())
        .await
    {
        Ok(user) => user,
        Err(error) => {
            error!(%error, "could not finish a sign-in");
            return Err(back_to_login(cx, &next, FAILED));
        }
    };
    match Member::for_entra_user(cx, &user).await? {
        Ok(member) => {
            session::start(cx, &member).await?;
            Ok(see_other(login::destination(cx, &next)))
        }
        Err(message) => Err(back_to_login(cx, &next, message)),
    }
}

const FAILED: &str = "サインインできませんでした。もう一度お試しください。";

/// Signs out of the application. The browser stays signed in at Microsoft, where other
/// applications may need it.
#[route(POST "./logout")]
pub async fn logout(cx: &Cx) -> Result<SeeOther> {
    Entra::get(cx).ok_or_not_found()?;
    session::end(cx).await?;
    Ok(see_other(href!(login::page).resolve(cx)))
}

/// Shows the login page again with a message, and keeps where to go afterwards.
fn back_to_login(cx: &Cx, next: &str, message: impl Into<String>) -> Error {
    let login = href!(login::page).query([("next", next)]).resolve(cx);
    rewrite(login, Body::empty())
        .method(Method::GET)
        .with(SignInProblem(message.into()))
        .into()
}
