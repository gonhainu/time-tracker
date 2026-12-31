//! Who is using the application.
//!
//! The prototype has no sign-in, so a cookie holds the id of whichever member the browser
//! picked on the login page. The layer in `app` calls [`identify`] once for every request and
//! turns away the ones without a user, so everything behind it takes the member that
//! [`current_user`] returns.
//!
//! To add authentication, find the member from its session in [`identify`], and replace
//! [`choose`] and the contents of the login page.

use topcoat::{
    Result,
    context::{Cx, try_context},
    cookie::{Cookie, Cookies, SameSite, cookies},
    router::error::unauthorized,
};

use super::member::Member;
use crate::db::db;

const COOKIE: &str = "current_member";

/// The member who is using the application, in the context of every request behind the login
/// page.
#[derive(Debug)]
pub struct CurrentUser(pub Member);

/// Finds the member who is using the application, or `None` if none is picked or the picked
/// one no longer exists.
pub async fn identify(cx: &Cx) -> Result<Option<Member>> {
    let id = cookies(cx)
        .get(COOKIE)
        .and_then(|cookie| cookie.value().parse::<u64>().ok());
    match id {
        Some(id) => Ok(Member::filter_by_id(id).first().exec(&mut db(cx)).await?),
        None => Ok(None),
    }
}

/// Returns the member who is using the application. Fails with 401 where the layer in `app`
/// did not run, so nothing is served to nobody by mistake.
pub fn current_user(cx: &Cx) -> Result<&Member> {
    match try_context::<CurrentUser>(cx) {
        Some(CurrentUser(member)) => Ok(member),
        None => Err(unauthorized().into()),
    }
}

/// Makes the member with the given id the current user, without checking who asks.
pub fn choose(cx: &Cx, id: u64) {
    cookies(cx).add(
        Cookie::build((COOKIE, id.to_string()))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax),
    );
}
