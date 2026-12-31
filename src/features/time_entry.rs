//! Time spent on projects.

use jiff::{
    Timestamp,
    civil::{Date, Weekday},
    tz,
};
use serde::{Deserialize, Serialize};
use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::member::Member;
use super::project::{Project, ProjectLabel};
use crate::db::db;

/// The longest time one entry can hold: a day.
const MAX_MINUTES: i64 = 24 * 60;

/// The message for someone who cannot enter time for a member.
const NOT_PERMITTED: &str = "この人の工数を入力する権限がありません。";

const BAD_DAY: &str = "日付が正しくありません。";

const NO_PROJECT: &str = "プロジェクトを選んでください。";

/// How many of the projects that a member last recorded time against are offered.
const RECENT_PROJECTS: i64 = 5;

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

    /// What the browser named the row that made the entry. If no answer arrives and the browser
    /// sends the row again, this finds the entry instead of recording it twice.
    #[unique]
    pub request_key: Option<String>,
}

/// A row of a day's table, as the browser sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct RowInput {
    /// The entry that the row stands for, or `None` for a new one.
    pub entry: Option<SeenEntry>,
    /// A random name for a new entry, the same each time the row is sent.
    pub key: Option<String>,
    /// The project of a new entry. An existing one keeps its project.
    pub project_id: Option<u64>,
    pub time: String,
    pub note: String,
}

/// An entry as the browser last knew it, to notice that someone else changed it since.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SeenEntry {
    pub id: u64,
    pub minutes: i64,
    pub note: String,
}

/// Why a row was not recorded or an entry not deleted.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The field to correct, if one is to blame.
    pub field: Option<RowField>,
    /// A message for the user.
    pub message: String,
    /// Set if someone else changed or deleted the entry in the meantime.
    pub conflict: Option<Conflict>,
}

impl Problem {
    fn new(field: Option<RowField>, message: &str) -> Self {
        Self {
            field,
            message: message.to_owned(),
            conflict: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowField {
    Project,
    Time,
}

/// What became of an entry that someone else changed: its current values, or nothing if it was
/// deleted.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Conflict {
    pub current: Option<CurrentEntry>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CurrentEntry {
    pub id: u64,
    pub minutes: i64,
    pub time: String,
    pub note: String,
    /// Who last saved it, if that is not the person it belongs to.
    pub entered_by: Option<String>,
}

/// Where a row goes: into a new entry of a project, or over the entry that it stands for.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    New { project_id: u64 },
    Existing(SeenEntry),
}

/// Reads a row: where it goes, its minutes, and its note.
fn read(row: &RowInput) -> std::result::Result<(Target, i64, String), Problem> {
    let target = match (&row.entry, row.project_id) {
        (Some(seen), _) => Target::Existing(seen.clone()),
        (None, Some(project_id)) => Target::New { project_id },
        (None, None) => return Err(Problem::new(Some(RowField::Project), NO_PROJECT)),
    };
    let time = row.time.trim();
    let minutes = if time.is_empty() && row.entry.is_some() {
        Err("時間を空にしても記録は消えません。消すときは「削除」を押してください。".to_owned())
    } else {
        parse_minutes(time)
    };
    match minutes {
        Ok(minutes) => Ok((target, minutes, row.note.trim().to_owned())),
        Err(message) => Err(Problem::new(Some(RowField::Time), &message)),
    }
}

impl TimeEntry {
    /// Returns a member's entries on one day in the order they were recorded, with their
    /// projects, products, and who entered them loaded.
    pub async fn on_day(cx: &Cx, member_id: u64, day: Date) -> Result<Vec<TimeEntry>> {
        let entries = TimeEntry::filter_by_member_id(member_id)
            .filter(TimeEntry::fields().work_date().eq(day))
            .include(TimeEntry::fields().project().product())
            .include(TimeEntry::fields().entered_by())
            .order_by(TimeEntry::fields().id().asc())
            .exec(&mut db(cx))
            .await?;
        Ok(entries)
    }

    /// Returns the projects that a member's time was last recorded against, latest first. The
    /// order is that of recording, not of the work dates.
    ///
    /// Toasty 0.11 has no typed grouping, so this is raw SQL.
    pub async fn recent_projects(cx: &Cx, member_id: u64) -> Result<Vec<ProjectLabel>> {
        let rows = toasty::sql::query(
            "SELECT p.id, d.name, p.name \
             FROM time_entries t \
             JOIN projects p ON p.id = t.project_id \
             JOIN products d ON d.id = p.product_id \
             WHERE t.member_id = $1 \
             GROUP BY p.id, d.id \
             ORDER BY MAX(t.created_at) DESC, MAX(t.id) DESC \
             LIMIT $2",
        )
        .bind(member_id.cast_signed())
        .bind(RECENT_PROJECTS)
        .exec(&mut db(cx))
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let Value::Record(row) = row else {
                    panic!("a query row is a record, got {row:?}");
                };
                match &row[..] {
                    [Value::I64(id), Value::String(product), Value::String(name)] => ProjectLabel {
                        id: id.cast_unsigned(),
                        product: product.clone(),
                        name: name.clone(),
                    },
                    _ => panic!("unexpected column types"),
                }
            })
            .collect())
    }

    /// Records a row of a member's day, if `user` can enter time for them, and returns the entry
    /// as it is then. Sending the same row again changes nothing. An entry that someone else
    /// changed since it was read is left alone.
    pub async fn record(
        cx: &Cx,
        user: &Member,
        member_id: u64,
        day: &str,
        row: &RowInput,
    ) -> Result<std::result::Result<CurrentEntry, Problem>> {
        if !user.can_enter_for(member_id) {
            return Ok(Err(Problem::new(None, NOT_PERMITTED)));
        }
        let Some(day) = parse_day(day) else {
            return Ok(Err(Problem::new(None, BAD_DAY)));
        };
        let (target, minutes, note) = match read(row) {
            Ok(row) => row,
            Err(problem) => return Ok(Err(problem)),
        };

        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        if !lock_member(&mut tx, member_id).await? {
            return Ok(Err(Problem::new(
                None,
                "対象者が見つかりません。削除された可能性があります。",
            )));
        }

        let id = match target {
            Target::Existing(seen) => {
                let current = lock_entry(&mut tx, member_id, day, seen.id).await?;
                match current {
                    // Also when an earlier attempt was recorded but its answer got lost.
                    Some((current, _)) if current.minutes == minutes && current.note == note => {
                        return Ok(Ok(current));
                    }
                    Some((current, _)) if current.is(&seen) => {}
                    changed => return Ok(Err(changed_since(changed))),
                }
                TimeEntry::filter_by_id(seen.id)
                    .update()
                    .entered_by_id(user.id)
                    .minutes(minutes)
                    .note(note.clone())
                    .exec(&mut tx)
                    .await?;
                seen.id
            }
            Target::New { project_id } => {
                if let Some(key) = &row.key {
                    let earlier = TimeEntry::filter_by_request_key(key.clone())
                        .first()
                        .exec(&mut tx)
                        .await?;
                    let earlier = match earlier {
                        Some(entry) => lock_entry(&mut tx, member_id, day, entry.id).await?,
                        None => None,
                    };
                    if let Some((current, name)) = earlier {
                        if current.minutes == minutes && current.note == note {
                            return Ok(Ok(current));
                        }
                        return Ok(Err(changed_since(Some((current, name)))));
                    }
                }
                let project = Project::filter_by_id(project_id)
                    .first()
                    .exec(&mut tx)
                    .await?;
                if project.is_none() {
                    return Ok(Err(Problem::new(
                        Some(RowField::Project),
                        "このプロジェクトは削除されています。",
                    )));
                }
                let entry = toasty::create!(TimeEntry {
                    member_id,
                    entered_by_id: user.id,
                    project_id,
                    work_date: day,
                    minutes,
                    note: note.clone(),
                    request_key: row.key.clone(),
                })
                .exec(&mut tx)
                .await?;
                entry.id
            }
        };
        tx.commit().await?;
        Ok(Ok(CurrentEntry {
            id,
            minutes,
            time: format_minutes(minutes),
            note,
            entered_by: (user.id != member_id).then(|| user.name.clone()),
        }))
    }

    /// Removes an entry of a member's day, if `user` can enter time for them and nobody
    /// changed it since it was read.
    pub async fn remove(
        cx: &Cx,
        user: &Member,
        member_id: u64,
        day: &str,
        seen: &SeenEntry,
    ) -> Result<std::result::Result<(), Problem>> {
        if !user.can_enter_for(member_id) {
            return Ok(Err(Problem::new(None, NOT_PERMITTED)));
        }
        let Some(day) = parse_day(day) else {
            return Ok(Err(Problem::new(None, BAD_DAY)));
        };
        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        match lock_entry(&mut tx, member_id, day, seen.id).await? {
            Some((current, _)) if current.is(seen) => {}
            // It is gone already, which is what was asked for.
            None => return Ok(Ok(())),
            changed => return Ok(Err(changed_since(changed))),
        }
        TimeEntry::filter_by_id(seen.id)
            .delete()
            .exec(&mut tx)
            .await?;
        tx.commit().await?;
        Ok(Ok(()))
    }
}

impl CurrentEntry {
    /// Whether the entry still has the values that were read.
    fn is(&self, seen: &SeenEntry) -> bool {
        self.minutes == seen.minutes && self.note == seen.note
    }
}

/// Makes others who record time for a member wait until the transaction ends, so that a row that
/// is sent again finds what the first attempt recorded. Returns false if there is no such member.
///
/// Toasty 0.11 has no row locks, so this is raw SQL.
async fn lock_member(tx: &mut toasty::Transaction<'_>, member_id: u64) -> Result<bool> {
    let rows = toasty::sql::query("SELECT id FROM members WHERE id = $1 FOR NO KEY UPDATE")
        .bind(member_id.cast_signed())
        .exec(tx)
        .await?;
    Ok(!rows.is_empty())
}

/// Locks an entry of a member's day until the transaction ends. Returns it with the name of who
/// last saved it, or `None` if there is none.
///
/// Toasty 0.11 has no row locks, so this is raw SQL.
async fn lock_entry(
    tx: &mut toasty::Transaction<'_>,
    member_id: u64,
    day: Date,
    id: u64,
) -> Result<Option<(CurrentEntry, String)>> {
    let rows = toasty::sql::query(
        "SELECT t.minutes, t.note, t.entered_by_id, m.name \
         FROM time_entries t JOIN members m ON m.id = t.entered_by_id \
         WHERE t.id = $1 AND t.member_id = $2 AND t.work_date = $3 \
         FOR UPDATE OF t",
    )
    .bind(id.cast_signed())
    .bind(member_id.cast_signed())
    .bind(day)
    .exec(tx)
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(None);
    };
    let Value::Record(row) = row else {
        panic!("a query row is a record, got {row:?}");
    };
    let [
        Value::I64(minutes),
        Value::String(note),
        Value::I64(entered_by),
        Value::String(name),
    ] = &row[..]
    else {
        panic!("unexpected column types");
    };
    let current = CurrentEntry {
        id,
        minutes: *minutes,
        time: format_minutes(*minutes),
        note: note.clone(),
        entered_by: (entered_by.cast_unsigned() != member_id).then(|| name.clone()),
    };
    Ok(Some((current, name.clone())))
}

/// Says what someone else did to an entry since it was read.
fn changed_since(current: Option<(CurrentEntry, String)>) -> Problem {
    let message = match &current {
        None => "この行を開いた後に、ほかの人がこの記録を削除しました。".to_owned(),
        Some((CurrentEntry { time, note, .. }, name)) => {
            let note = if note.is_empty() {
                String::new()
            } else {
                format!("「{note}」")
            };
            format!(
                "この行を開いた後に、{name}がこの記録を変えました。いまの値は {time}{note} です。"
            )
        }
    };
    Problem {
        field: None,
        message,
        conflict: Some(Conflict {
            current: current.map(|(current, _)| current),
        }),
    }
}

/// Parses the value of a date input. Years far from today are typing mistakes, and some of them
/// do not fit in the database.
pub fn parse_day(value: &str) -> Option<Date> {
    value
        .parse::<Date>()
        .ok()
        .filter(|day| (1900..3000).contains(&day.year()))
}

/// The day of the week, such as `水`.
pub fn weekday_label(day: Date) -> &'static str {
    match day.weekday() {
        Weekday::Monday => "月",
        Weekday::Tuesday => "火",
        Weekday::Wednesday => "水",
        Weekday::Thursday => "木",
        Weekday::Friday => "金",
        Weekday::Saturday => "土",
        Weekday::Sunday => "日",
    }
}

/// Whether a day is a Saturday or Sunday. Public holidays are not known.
pub fn is_weekend(day: Date) -> bool {
    matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday)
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

    fn row(entry: Option<SeenEntry>, project_id: Option<u64>, time: &str, note: &str) -> RowInput {
        RowInput {
            entry,
            key: None,
            project_id,
            time: time.to_owned(),
            note: note.to_owned(),
        }
    }

    fn seen() -> SeenEntry {
        SeenEntry {
            id: 7,
            minutes: 90,
            note: "照合".to_owned(),
        }
    }

    #[test]
    fn rows_are_read_with_where_they_go() {
        assert_eq!(
            read(&row(None, Some(3), " 0:45 ", " 送付 ")),
            Ok((Target::New { project_id: 3 }, 45, "送付".to_owned()))
        );
        // An entry keeps its project.
        assert_eq!(
            read(&row(Some(seen()), Some(3), "2", "")),
            Ok((Target::Existing(seen()), 120, String::new()))
        );
    }

    #[test]
    fn unusable_rows_name_the_field_to_correct() {
        for (input, field) in [
            (row(None, None, "1", ""), RowField::Project),
            (row(None, Some(3), "", "メモだけ"), RowField::Time),
            (row(None, Some(3), "abc", ""), RowField::Time),
            (row(Some(seen()), None, "", "照合"), RowField::Time),
        ] {
            assert_eq!(read(&input).unwrap_err().field, Some(field), "{input:?}");
        }
    }

    #[test]
    fn days_far_from_today_are_rejected() {
        assert!(parse_day("2026-12-01").is_some());
        for value in ["", "abc", "2026-02-30", "0202-12-01", "-009999-01-01"] {
            assert_eq!(parse_day(value), None, "{value:?} should be rejected");
        }
    }

    #[test]
    fn minutes_format_as_hours_and_minutes() {
        assert_eq!(format_minutes(5), "0:05");
        assert_eq!(format_minutes(90), "1:30");
        assert_eq!(format_minutes(6_000), "100:00");
    }
}
