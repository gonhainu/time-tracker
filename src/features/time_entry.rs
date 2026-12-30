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
}

/// A row of a day's table, as the browser sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct RowInput {
    /// The entry that the row was opened with, or `None` for a new one.
    pub entry: Option<SeenEntry>,
    /// The project of a new entry. An existing one keeps its project.
    pub project_id: Option<u64>,
    pub time: String,
    pub note: String,
}

/// An entry as it was when the table was opened, to notice that someone else changed it since.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SeenEntry {
    pub id: u64,
    pub minutes: i64,
    pub note: String,
}

/// Why a day's table was not saved. Nothing in it was.
#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    /// A message for the user about the whole table.
    Table(String),
    /// What is wrong with each unusable row.
    Rows(Vec<RowProblem>),
}

/// What is wrong with a row.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct RowProblem {
    /// The position of the row in the input.
    pub row: usize,
    pub field: RowField,
    /// A message for the user.
    pub message: String,
    /// Set if someone else changed or deleted the entry in the meantime.
    pub conflict: Option<Conflict>,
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
    pub minutes: i64,
    pub time: String,
    pub note: String,
}

/// A change to one entry that a row asks for.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Create {
        row: usize,
        project_id: u64,
        minutes: i64,
        note: String,
    },
    Update {
        row: usize,
        seen: SeenEntry,
        minutes: i64,
        note: String,
    },
}

/// Works out what to save. Rows that are empty or unchanged need nothing.
fn changes(rows: &[RowInput]) -> std::result::Result<Vec<Change>, Vec<RowProblem>> {
    let mut changes = Vec::new();
    let mut problems = Vec::new();
    for (row, input) in rows.iter().enumerate() {
        let mut problem = |field, message: String| {
            problems.push(RowProblem {
                row,
                field,
                message,
                conflict: None,
            });
        };
        let time = input.time.trim();
        let note = input.note.trim();
        if input.entry.is_none() && time.is_empty() && note.is_empty() {
            continue;
        }

        let minutes = if !time.is_empty() {
            parse_minutes(time)
        } else if input.entry.is_some() {
            Err("時間を空にしても記録は消えません。消すときは「削除」を押してください。".to_owned())
        } else {
            Err("時間を入力してください。".to_owned())
        };
        if input.entry.is_none() && input.project_id.is_none() {
            problem(RowField::Project, NO_PROJECT.to_owned());
        }
        let minutes = match minutes {
            Ok(minutes) => minutes,
            Err(message) => {
                problem(RowField::Time, message);
                continue;
            }
        };

        match (&input.entry, input.project_id) {
            (Some(seen), _) => {
                if seen.minutes != minutes || seen.note.trim() != note {
                    changes.push(Change::Update {
                        row,
                        seen: seen.clone(),
                        minutes,
                        note: note.to_owned(),
                    });
                }
            }
            (None, Some(project_id)) => changes.push(Change::Create {
                row,
                project_id,
                minutes,
                note: note.to_owned(),
            }),
            // Reported above.
            (None, None) => {}
        }
    }
    if problems.is_empty() {
        Ok(changes)
    } else {
        Err(problems)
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

    /// Saves the changed rows of a member's day in one transaction, if `user` can enter time
    /// for them, and returns how many there were. One unusable row keeps all of them from
    /// being saved, and so does an entry that someone else changed since it was read.
    pub async fn save_day(
        cx: &Cx,
        user: &Member,
        member_id: u64,
        day: &str,
        rows: &[RowInput],
    ) -> Result<std::result::Result<usize, Rejection>> {
        if !user.can_enter_for(member_id) {
            return Ok(Err(Rejection::Table(NOT_PERMITTED.to_owned())));
        }
        let Some(day) = parse_day(day) else {
            return Ok(Err(Rejection::Table("日付が正しくありません。".to_owned())));
        };
        let changes = match changes(rows) {
            Ok(changes) => changes,
            Err(problems) => return Ok(Err(Rejection::Rows(problems))),
        };

        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        let member = Member::filter_by_id(member_id)
            .first()
            .exec(&mut tx)
            .await?;
        if member.is_none() {
            return Ok(Err(Rejection::Table(
                "対象者が見つかりません。削除された可能性があります。".to_owned(),
            )));
        }

        // Everything is checked before the first write, so all problems are reported at once.
        let mut problems = Vec::new();
        for change in &changes {
            let problem = match change {
                Change::Create {
                    row, project_id, ..
                } => {
                    let project = Project::filter_by_id(*project_id)
                        .first()
                        .exec(&mut tx)
                        .await?;
                    project.is_none().then(|| RowProblem {
                        row: *row,
                        field: RowField::Project,
                        message: "このプロジェクトは削除されています。".to_owned(),
                        conflict: None,
                    })
                }
                Change::Update { row, seen, .. } => lock_unchanged(&mut tx, member_id, day, seen)
                    .await?
                    .err()
                    .map(|(message, conflict)| RowProblem {
                        row: *row,
                        field: RowField::Time,
                        message,
                        conflict: Some(conflict),
                    }),
            };
            problems.extend(problem);
        }
        if !problems.is_empty() {
            return Ok(Err(Rejection::Rows(problems)));
        }

        let saved = changes.len();
        for change in changes {
            match change {
                Change::Create {
                    project_id,
                    minutes,
                    note,
                    ..
                } => {
                    toasty::create!(TimeEntry {
                        member_id,
                        entered_by_id: user.id,
                        project_id,
                        work_date: day,
                        minutes,
                        note,
                    })
                    .exec(&mut tx)
                    .await?;
                }
                Change::Update {
                    seen,
                    minutes,
                    note,
                    ..
                } => {
                    TimeEntry::filter_by_id(seen.id)
                        .update()
                        .entered_by_id(user.id)
                        .minutes(minutes)
                        .note(note)
                        .exec(&mut tx)
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(Ok(saved))
    }

    /// Removes an entry of a member's day, if `user` can enter time for them and nobody
    /// changed it since it was read. The inner error is a message for the user, with the
    /// entry's current values if they are the reason.
    pub async fn remove(
        cx: &Cx,
        user: &Member,
        member_id: u64,
        day: &str,
        seen: &SeenEntry,
    ) -> Result<std::result::Result<(), (String, Option<Conflict>)>> {
        if !user.can_enter_for(member_id) {
            return Ok(Err((NOT_PERMITTED.to_owned(), None)));
        }
        let Some(day) = parse_day(day) else {
            return Ok(Err(("日付が正しくありません。".to_owned(), None)));
        };
        let mut db = db(cx);
        let mut tx = db.transaction().await?;
        match lock_unchanged(&mut tx, member_id, day, seen).await? {
            Ok(()) => {}
            // Someone removed it already, which is what was asked for.
            Err((_, Conflict { current: None })) => return Ok(Ok(())),
            Err((message, conflict)) => return Ok(Err((message, Some(conflict)))),
        }
        TimeEntry::filter_by_id(seen.id)
            .delete()
            .exec(&mut tx)
            .await?;
        tx.commit().await?;
        Ok(Ok(()))
    }
}

/// Locks an entry of a member's day until the transaction ends, if it still has the values that
/// were read. Otherwise returns a message for the user and what became of it.
///
/// Toasty 0.11 has no row locks, so this is raw SQL.
async fn lock_unchanged(
    tx: &mut toasty::Transaction<'_>,
    member_id: u64,
    day: Date,
    seen: &SeenEntry,
) -> Result<std::result::Result<(), (String, Conflict)>> {
    let rows = toasty::sql::query(
        "SELECT t.minutes, t.note, m.name \
         FROM time_entries t JOIN members m ON m.id = t.entered_by_id \
         WHERE t.id = $1 AND t.member_id = $2 AND t.work_date = $3 \
         FOR UPDATE OF t",
    )
    .bind(seen.id.cast_signed())
    .bind(member_id.cast_signed())
    .bind(day)
    .exec(tx)
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok(Err((
            "表を開いた後に、ほかの人がこの記録を削除しました。\
             残す場合は、もう一度保存すると新しい記録になります。"
                .to_owned(),
            Conflict { current: None },
        )));
    };
    let Value::Record(row) = row else {
        panic!("a query row is a record, got {row:?}");
    };
    let [
        Value::I64(minutes),
        Value::String(note),
        Value::String(name),
    ] = &row[..]
    else {
        panic!("unexpected column types");
    };
    if *minutes == seen.minutes && *note == seen.note {
        return Ok(Ok(()));
    }
    let time = format_minutes(*minutes);
    let shown = if note.is_empty() {
        time.clone()
    } else {
        format!("{time}「{note}」")
    };
    Ok(Err((
        format!(
            "表を開いた後に、{name}がこの記録を変えました。いまの値は {shown} です。\
             もう一度操作すると、{name}の変更は失われ、あなたの操作で置き換わります。"
        ),
        Conflict {
            current: Some(CurrentEntry {
                minutes: *minutes,
                time,
                note: note.clone(),
            }),
        },
    )))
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

    fn row(
        entry: Option<(i64, &str)>,
        project_id: Option<u64>,
        time: &str,
        note: &str,
    ) -> RowInput {
        RowInput {
            entry: entry.map(|(minutes, note)| SeenEntry {
                id: 7,
                minutes,
                note: note.to_owned(),
            }),
            project_id,
            time: time.to_owned(),
            note: note.to_owned(),
        }
    }

    #[test]
    fn only_changed_rows_are_saved() {
        let rows = [
            row(Some((90, "照合")), Some(1), "1:30", "照合"),
            // The same time and note, written differently.
            row(Some((90, "照合")), Some(1), " 1.5 ", " 照合 "),
            row(None, Some(1), "", "  "),
            row(None, None, "", ""),
            row(Some((90, "照合")), Some(1), "2", "照合"),
            row(Some((90, "照合")), Some(1), "1:30", ""),
            row(None, Some(3), "0:45", " 送付 "),
        ];
        let seen = SeenEntry {
            id: 7,
            minutes: 90,
            note: "照合".to_owned(),
        };
        assert_eq!(
            changes(&rows),
            Ok(vec![
                Change::Update {
                    row: 4,
                    seen: seen.clone(),
                    minutes: 120,
                    note: "照合".to_owned(),
                },
                Change::Update {
                    row: 5,
                    seen,
                    minutes: 90,
                    note: String::new(),
                },
                Change::Create {
                    row: 6,
                    project_id: 3,
                    minutes: 45,
                    note: "送付".to_owned(),
                },
            ])
        );
    }

    #[test]
    fn one_unusable_row_rejects_all_and_every_problem_is_reported() {
        let rows = [
            row(None, Some(1), "1", ""),
            row(None, Some(1), "", "メモだけ"),
            row(Some((90, "")), Some(1), "", ""),
            row(None, None, "abc", ""),
        ];
        let problems: Vec<_> = changes(&rows)
            .unwrap_err()
            .into_iter()
            .map(|problem| (problem.row, problem.field))
            .collect();
        assert_eq!(
            problems,
            [
                (1, RowField::Time),
                (2, RowField::Time),
                (3, RowField::Project),
                (3, RowField::Time),
            ]
        );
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
