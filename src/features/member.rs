//! The people who record time.

use topcoat::{Result, context::Cx};

use super::entra::EntraUser;
use super::time_entry::TimeEntry;
use crate::db::db;

const NAME_MISSING: &str = "名前を入力してください。";

/// A person who records time, and a user of the application.
#[derive(Debug, toasty::Model)]
pub struct Member {
    #[key]
    #[auto]
    pub id: u64,

    #[unique]
    pub name: String,

    /// Whether the member can record, edit, and delete other members' time.
    pub can_enter_for_others: bool,

    /// The Microsoft Entra ID user who signs in as this member, by object id. `None` for
    /// members who were registered by hand; nobody can sign in as them.
    #[unique]
    pub entra_oid: Option<String>,
}

impl Member {
    /// Whether this member can see and change the time of the member with the given id.
    pub fn can_enter_for(&self, member_id: u64) -> bool {
        self.id == member_id || self.can_enter_for_others
    }

    /// Returns every member by name.
    pub async fn list(cx: &Cx) -> Result<Vec<Member>> {
        let members = Member::all()
            .order_by(Member::fields().name().asc())
            .exec(&mut db(cx))
            .await?;
        Ok(members)
    }

    /// Registers the first member, who can enter time for others so that somebody can. The
    /// inner error is a message for the user.
    pub async fn register_first(
        cx: &Cx,
        name: &str,
    ) -> Result<std::result::Result<Member, String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err(NAME_MISSING.to_owned()));
        }

        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        // Two people could otherwise both be the first.
        toasty::sql::statement("LOCK TABLE members IN SHARE ROW EXCLUSIVE MODE")
            .exec(&mut tx)
            .await?;
        if Member::all().first().exec(&mut tx).await?.is_some() {
            return Ok(Err(
                "先に登録された人がいます。名前を選んでください。".to_owned()
            ));
        }
        let member = toasty::create!(Member {
            name,
            can_enter_for_others: true
        })
        .exec(&mut tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(member))
    }

    /// Finds the member that a Microsoft Entra ID user signs in as, or registers one with the
    /// user's name on the first sign-in. The very first member can enter time for others, as
    /// in [`Member::register_first`]. The inner error is a message for the user.
    pub async fn for_entra_user(
        cx: &Cx,
        user: &EntraUser,
    ) -> Result<std::result::Result<Member, String>> {
        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        // Two sign-ins could otherwise both be the first, of one user or of everybody.
        toasty::sql::statement("LOCK TABLE members IN SHARE ROW EXCLUSIVE MODE")
            .exec(&mut tx)
            .await?;
        let known = Member::filter_by_entra_oid(user.oid.clone())
            .first()
            .exec(&mut tx)
            .await?;
        if let Some(member) = known {
            return Ok(Ok(member));
        }

        let name = user.name.trim();
        if name.is_empty() {
            return Ok(Err(
                "Microsoftのアカウントに表示名がないため、メンバーに登録できません。".to_owned(),
            ));
        }
        // It may be somebody else with the same name, so this never takes over a member.
        if Member::filter_by_name(name)
            .first()
            .exec(&mut tx)
            .await?
            .is_some()
        {
            return Ok(Err(format!(
                "「{name}」という名前のメンバーがすでにいます。\
                 別の人の可能性があるため、サインインできません。"
            )));
        }
        let first = Member::all().first().exec(&mut tx).await?.is_none();
        let member = toasty::create!(Member {
            name,
            can_enter_for_others: first,
            entra_oid: user.oid.clone()
        })
        .exec(&mut tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(member))
    }

    /// Adds a member, or updates the one with the given id. The inner error is a message
    /// for the user.
    pub async fn save(
        cx: &Cx,
        id: Option<u64>,
        name: &str,
        can_enter_for_others: bool,
    ) -> Result<std::result::Result<(), String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err(NAME_MISSING.to_owned()));
        }

        let mut db = db(cx);
        let same_name = Member::filter_by_name(name).first().exec(&mut db).await?;
        if same_name.is_some_and(|member| Some(member.id) != id) {
            return Ok(Err("同じ名前のメンバーがいます。".to_owned()));
        }

        match id {
            None => {
                toasty::create!(Member {
                    name,
                    can_enter_for_others
                })
                .exec(&mut db)
                .await?;
            }
            Some(id) => {
                let Some(mut member) = Member::filter_by_id(id).first().exec(&mut db).await? else {
                    return Ok(Err("メンバーが見つかりません。".to_owned()));
                };
                member
                    .update()
                    .name(name)
                    .can_enter_for_others(can_enter_for_others)
                    .exec(&mut db)
                    .await?;
            }
        }
        Ok(Ok(()))
    }

    /// Removes a member who has no time and has recorded none for others. The inner error is a message for the user.
    pub async fn remove(cx: &Cx, id: u64) -> Result<std::result::Result<(), String>> {
        let mut db = db(cx);
        let own = TimeEntry::filter_by_member_id(id)
            .first()
            .exec(&mut db)
            .await?;
        let entered = TimeEntry::filter_by_entered_by_id(id)
            .first()
            .exec(&mut db)
            .await?;
        if own.is_some() || entered.is_some() {
            return Ok(Err(
                "工数の記録か代理入力があるメンバーは削除できません。".to_owned()
            ));
        }
        Member::filter_by_id(id).delete().exec(&mut db).await?;
        Ok(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: u64, can_enter_for_others: bool) -> Member {
        Member {
            id,
            name: String::new(),
            can_enter_for_others,
            entra_oid: None,
        }
    }

    #[test]
    fn only_permitted_members_enter_for_others() {
        assert!(member(1, false).can_enter_for(1));
        assert!(!member(1, false).can_enter_for(2));
        assert!(member(1, true).can_enter_for(2));
    }
}
