//! The sessions of browsers that are signed in.

use std::fmt::Write;

use jiff::Timestamp;
use topcoat::{
    Result,
    context::Cx,
    session::{self, TokenHash},
};

use super::member::Member;
use crate::db::db;

/// A browser that is signed in as a member. The browser holds the token itself in a cookie.
#[derive(Debug, toasty::Model)]
pub struct Session {
    /// The hash of the token, in hexadecimal digits.
    #[key]
    pub token_hash: String,

    #[index]
    pub member_id: u64,

    #[belongs_to(key = member_id, references = id)]
    pub member: toasty::Deferred<Member>,

    pub expires_at: Timestamp,
}

/// Signs the browser in as the given member, ending the session it had before.
pub async fn start(cx: &Cx, member: &Member) -> Result<()> {
    end(cx).await?;
    let mut db = db(cx);
    // Nothing else removes the sessions that were left to expire.
    Session::filter(Session::fields().expires_at().le(Timestamp::now()))
        .delete()
        .exec(&mut db)
        .await?;

    let started = session::start(cx).await?;
    toasty::create!(Session {
        token_hash: hex(&started.token_hash),
        member_id: member.id,
        expires_at: Timestamp::try_from(started.expires_at)?
    })
    .exec(&mut db)
    .await?;
    Ok(())
}

/// Returns the member that the browser is signed in as, or `None` without a valid session.
pub async fn member(cx: &Cx) -> Result<Option<Member>> {
    let Some(hash) = session::token_hash(cx).await? else {
        return Ok(None);
    };
    let mut db = db(cx);
    let session = Session::filter_by_token_hash(hex(&hash))
        .first()
        .exec(&mut db)
        .await?;
    match session {
        Some(session) if session.expires_at > Timestamp::now() => {
            Ok(Member::filter_by_id(session.member_id)
                .first()
                .exec(&mut db)
                .await?)
        }
        _ => Ok(None),
    }
}

/// Signs the browser out of the application.
pub async fn end(cx: &Cx) -> Result<()> {
    if let Some(hash) = session::stop(cx).await? {
        Session::filter_by_token_hash(hex(&hash))
            .delete()
            .exec(&mut db(cx))
            .await?;
    }
    Ok(())
}

fn hex(hash: &TokenHash) -> String {
    hash.iter().fold(String::new(), |mut digits, byte| {
        // Writing to a string cannot fail.
        let _ = write!(digits, "{byte:02x}");
        digits
    })
}
