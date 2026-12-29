//! The people who record time.

use topcoat::{Result, context::Cx};

use super::time_entry::TimeEntry;
use crate::db::db;

/// A person who records time. There is no sign-in yet, so anyone can record as anyone.
#[derive(Debug, toasty::Model)]
pub struct Member {
    #[key]
    #[auto]
    pub id: u64,

    #[unique]
    pub name: String,
}

impl Member {
    /// Returns every member by name.
    pub async fn list(cx: &Cx) -> Result<Vec<Member>> {
        let members = Member::all()
            .order_by(Member::fields().name().asc())
            .exec(&mut db(cx))
            .await?;
        Ok(members)
    }

    /// Adds a member, or renames the one with the given id. The inner error is a message
    /// for the user.
    pub async fn save(
        cx: &Cx,
        id: Option<u64>,
        name: &str,
    ) -> Result<std::result::Result<(), String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err("名前を入力してください。".to_owned()));
        }

        let mut db = db(cx);
        let same_name = Member::filter_by_name(name).first().exec(&mut db).await?;
        if same_name.is_some_and(|member| Some(member.id) != id) {
            return Ok(Err("同じ名前のメンバーがいます。".to_owned()));
        }

        match id {
            None => {
                toasty::create!(Member { name }).exec(&mut db).await?;
            }
            Some(id) => {
                let Some(mut member) = Member::filter_by_id(id).first().exec(&mut db).await? else {
                    return Ok(Err("メンバーが見つかりません。".to_owned()));
                };
                member.update().name(name).exec(&mut db).await?;
            }
        }
        Ok(Ok(()))
    }

    /// Removes a member who has no recorded time. The inner error is a message for the user.
    pub async fn remove(cx: &Cx, id: u64) -> Result<std::result::Result<(), String>> {
        let mut db = db(cx);
        let entry = TimeEntry::filter_by_member_id(id)
            .first()
            .exec(&mut db)
            .await?;
        if entry.is_some() {
            return Ok(Err(
                "工数が記録されているメンバーは削除できません。".to_owned()
            ));
        }
        Member::filter_by_id(id).delete().exec(&mut db).await?;
        Ok(Ok(()))
    }
}
