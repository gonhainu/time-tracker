//! Time spent on projects.

use jiff::{Timestamp, civil::Date, tz};
use topcoat::{Result, context::Cx};

use super::member::Member;
use super::project::Project;
use crate::db::db;

/// The longest time one entry can hold: a day.
const MAX_MINUTES: i64 = 24 * 60;

/// The message for someone who cannot enter time for a member.
const NOT_PERMITTED: &str = "この人の工数を入力する権限がありません。";

/// How many entries the list shows.
pub const LIST_LIMIT: usize = 100;

/// Time one member spent on one project on one day.
#[derive(Debug, toasty::Model)]
pub struct TimeEntry {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub member_id: u64,

    #[belongs_to(key = member_id, references = id)]
    pub member: toasty::Deferred<Member>,

    /// Who last saved the entry: the member, or someone who can enter time for them.
    #[index]
    pub entered_by_id: u64,

    #[belongs_to(key = entered_by_id, references = id)]
    pub entered_by: toasty::Deferred<Member>,

    #[index]
    pub project_id: u64,

    #[belongs_to(key = project_id, references = id)]
    pub project: toasty::Deferred<Project>,

    pub work_date: Date,

    pub minutes: i64,

    pub note: String,

    /// When the entry was first recorded, to tell same-day entries from later ones.
    #[auto]
    pub created_at: Timestamp,
}

impl TimeEntry {
    /// Returns a member's newest entries by work date, with their projects, products,
    /// and who entered them loaded.
    pub async fn recent(cx: &Cx, member_id: u64) -> Result<Vec<TimeEntry>> {
        let entries = TimeEntry::filter_by_member_id(member_id)
            .include(TimeEntry::fields().project().product())
            .include(TimeEntry::fields().entered_by())
            .order_by((
                TimeEntry::fields().work_date().desc(),
                TimeEntry::fields().id().desc(),
            ))
            .limit(LIST_LIMIT)
            .exec(&mut db(cx))
            .await?;
        Ok(entries)
    }

    /// Adds an entry for a member, or updates the member's entry with the given id, if
    /// `user` can enter time for them. The inner error is a message for the user.
    #[allow(clippy::too_many_arguments)]
    pub async fn save(
        cx: &Cx,
        user: &Member,
        id: Option<u64>,
        member_id: &str,
        work_date: &str,
        project_id: &str,
        time: &str,
        note: &str,
    ) -> Result<std::result::Result<(), String>> {
        let Ok(work_date) = work_date.parse::<Date>() else {
            return Ok(Err("作業日を入力してください。".to_owned()));
        };
        let minutes = match parse_minutes(time) {
            Ok(minutes) => minutes,
            Err(message) => return Ok(Err(message)),
        };
        let note = note.trim();

        let mut db = db(cx);
        let member = match member_id.parse::<u64>() {
            Ok(id) => Member::filter_by_id(id).first().exec(&mut db).await?,
            Err(_) => None,
        };
        let Some(member) = member else {
            return Ok(Err("対象者を選んでください。".to_owned()));
        };
        if !user.can_enter_for(member.id) {
            return Ok(Err(NOT_PERMITTED.to_owned()));
        }
        let project = match project_id.parse::<u64>() {
            Ok(id) => Project::filter_by_id(id).first().exec(&mut db).await?,
            Err(_) => None,
        };
        let Some(project) = project else {
            return Ok(Err("プロジェクトを選んでください。".to_owned()));
        };

        match id {
            None => {
                toasty::create!(TimeEntry {
                    member_id: member.id,
                    entered_by_id: user.id,
                    project_id: project.id,
                    work_date,
                    minutes,
                    note,
                })
                .exec(&mut db)
                .await?;
            }
            Some(id) => {
                let entry = TimeEntry::filter_by_id(id).first().exec(&mut db).await?;
                let Some(mut entry) = entry.filter(|entry| entry.member_id == member.id) else {
                    return Ok(Err("修正する工数が見つかりません。".to_owned()));
                };
                entry
                    .update()
                    .entered_by_id(user.id)
                    .project_id(project.id)
                    .work_date(work_date)
                    .minutes(minutes)
                    .note(note)
                    .exec(&mut db)
                    .await?;
            }
        }
        Ok(Ok(()))
    }

    /// Removes an entry, if `user` can enter time for its member. The inner error is a
    /// message for the user.
    pub async fn remove(
        cx: &Cx,
        user: &Member,
        id: u64,
    ) -> Result<std::result::Result<(), String>> {
        let mut db = db(cx);
        let entry = TimeEntry::filter_by_id(id).first().exec(&mut db).await?;
        // Someone may have removed it already.
        let Some(entry) = entry else {
            return Ok(Ok(()));
        };
        if !user.can_enter_for(entry.member_id) {
            return Ok(Err(NOT_PERMITTED.to_owned()));
        }
        TimeEntry::filter_by_id(id).delete().exec(&mut db).await?;
        Ok(Ok(()))
    }
}

/// Today's date in Japan, which has no daylight saving time.
pub fn today() -> Date {
    Timestamp::now()
        .to_zoned(tz::offset(9).to_time_zone())
        .date()
}

/// Formats minutes as hours and minutes, such as `1:30`.
pub fn format_minutes(minutes: i64) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// Parses a time as hours and minutes (`1:30`) or as decimal hours (`1.5`), rounded to
/// the nearest minute.
fn parse_minutes(input: &str) -> std::result::Result<i64, String> {
    let input = normalize_number(input);
    let minutes = if let Some((hours, minutes)) = input.split_once(':') {
        match (digits(hours), digits(minutes)) {
            (Some(hours), Some(minutes)) if minutes < 60 => Some(hours * 60 + minutes),
            _ => None,
        }
    } else if let Some((hours, fraction)) = input.split_once('.') {
        match (digits(hours), digits(fraction)) {
            (Some(hours), Some(value)) => {
                let scale = 10_i64.pow(u32::try_from(fraction.len()).unwrap_or(0));
                Some(hours * 60 + (value * 60 + scale / 2) / scale)
            }
            _ => None,
        }
    } else {
        digits(&input).map(|hours| hours * 60)
    };

    minutes
        .filter(|minutes| (1..=MAX_MINUTES).contains(minutes))
        .ok_or_else(|| {
            "時間は「1:30」または「1.5」の形で、24時間以内で入力してください。".to_owned()
        })
}

/// Trims a typed number and turns the full-width characters of Japanese input into ASCII.
fn normalize_number(input: &str) -> String {
    input
        .trim()
        .chars()
        .map(|c| match c {
            '０'..='９' | '：' | '．' | '－' => {
                char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c)
            }
            _ => c,
        })
        .collect()
}

/// Parses up to four ASCII digits, enough for any valid part of a time.
fn digits(input: &str) -> Option<i64> {
    let valid = (1..=4).contains(&input.len()) && input.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| input.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deliberate_failure_to_check_the_report() {
        assert_eq!(parse_minutes("1:30"), Ok(91));
    }

    #[test]
    fn times_parse_as_clock_or_decimal_hours() {
        assert_eq!(parse_minutes("1:30"), Ok(90));
        assert_eq!(parse_minutes("0:05"), Ok(5));
        assert_eq!(parse_minutes("1.5"), Ok(90));
        assert_eq!(parse_minutes("0.25"), Ok(15));
        assert_eq!(parse_minutes("0.33"), Ok(20));
        assert_eq!(parse_minutes("2"), Ok(120));
        assert_eq!(parse_minutes(" １：３０ "), Ok(90));
        assert_eq!(parse_minutes("24:00"), Ok(1440));
    }

    #[test]
    fn unusable_times_are_rejected() {
        for input in [
            "",
            "0",
            "0:00",
            "-1",
            "+1",
            "1:60",
            "24:01",
            "abc",
            "1:",
            "1.",
            "1,5",
            "１，５",
            "99999",
        ] {
            assert!(
                parse_minutes(input).is_err(),
                "{input:?} should be rejected"
            );
        }
    }

    #[test]
    fn minutes_format_as_hours_and_minutes() {
        assert_eq!(format_minutes(5), "0:05");
        assert_eq!(format_minutes(90), "1:30");
        assert_eq!(format_minutes(6_000), "100:00");
    }
}
