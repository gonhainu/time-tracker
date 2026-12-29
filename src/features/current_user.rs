//! Who is using the application.
//!
//! The prototype has no sign-in, so a cookie holds the id of whichever member the browser
//! picked. To add authentication, find the member from its session in [`current_user`] and
//! drop [`choose`]. Everything else takes the member that [`current_user`] returns.

use topcoat::{
    Result,
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies},
};

use super::member::Member;
use crate::db::db;

const COOKIE: &str = "current_member";

/// Returns the member who is using the application, or `None` if none is picked.
pub async fn current_user(cx: &Cx) -> Result<Option<Member>> {
    let id = cookies(cx)
        .get(COOKIE)
        .and_then(|cookie| cookie.value().parse::<u64>().ok());
    match id {
        Some(id) => Ok(Member::filter_by_id(id).first().exec(&mut db(cx)).await?),
        None => Ok(None),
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
