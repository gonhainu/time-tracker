//! Everyone's time in a period: the totals to check, and CSV for calculations made outside the
//! application.

use jiff::civil::Date;
use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::member::Member;
use super::project::capitalized_label;
use super::time_entry::{TimeEntry, parse_day, today};
use crate::db::db;

/// The days to add up or export, including both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub from: Date,
    pub to: Date,
}

impl Period {
    /// The whole of the current month.
    pub fn this_month() -> Period {
        let today = today();
        Period {
            from: today.first_of_month(),
            to: today.last_of_month(),
        }
    }

    /// Parses the values of two date inputs. The error is a message for the user.
    pub fn parse(from: &str, to: &str) -> std::result::Result<Period, String> {
        let Some(from) = parse_day(from) else {
            return Err("開始日を正しく入力してください。".to_owned());
        };
        let Some(to) = parse_day(to) else {
            return Err("終了日を正しく入力してください。".to_owned());
        };
        if to < from {
            return Err("終了日が開始日より前です。開始日以降の日付にしてください。".to_owned());
        }
        Ok(Period { from, to })
    }
}

/// Whether the user can export, which reveals everyone's time.
pub fn can_export(user: &Member) -> bool {
    user.can_enter_for_others
}

/// Everyone's total time in a period, and what to check before passing it on.
#[derive(Debug, PartialEq, Eq)]
pub struct Totals {
    /// Every member by name, including those without time.
    pub members: Vec<MemberTotal>,
    /// The minutes on projects without a decision about capitalizing their cost.
    pub undecided: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MemberTotal {
    pub id: u64,
    pub name: String,
    pub minutes: i64,
}

impl Totals {
    /// Adds up the time of each member. Members without time are included with 0 minutes,
    /// because they may have forgotten to record it.
    ///
    /// Check [`can_export`] first. Toasty 0.11 has no typed sum or grouping, so this is raw
    /// SQL.
    pub async fn load(cx: &Cx, period: Period) -> Result<Totals> {
        let rows = toasty::sql::query(
            "SELECT m.id, m.name, COALESCE(SUM(t.minutes), 0)::BIGINT, \
                 COALESCE(SUM(t.minutes) FILTER (WHERE p.capitalized IS NULL), 0)::BIGINT \
             FROM members m \
             LEFT JOIN time_entries t \
                 ON t.member_id = m.id AND t.work_date BETWEEN $1 AND $2 \
             LEFT JOIN projects p ON p.id = t.project_id \
             GROUP BY m.id \
             ORDER BY m.name",
        )
        .bind(period.from)
        .bind(period.to)
        .exec(&mut db(cx))
        .await?;

        let mut totals = Totals {
            members: Vec::with_capacity(rows.len()),
            undecided: 0,
        };
        for row in rows {
            let Value::Record(row) = row else {
                panic!("a query row is a record, got {row:?}");
            };
            let [
                Value::I64(id),
                Value::String(name),
                Value::I64(minutes),
                Value::I64(undecided),
            ] = &row[..]
            else {
                panic!("unexpected column types");
            };
            totals.undecided += undecided;
            totals.members.push(MemberTotal {
                id: id.cast_unsigned(),
                name: name.clone(),
                minutes: *minutes,
            });
        }
        Ok(totals)
    }

    pub fn total(&self) -> i64 {
        self.members.iter().map(|member| member.minutes).sum()
    }

    /// How many members have no time in the period.
    pub fn without_time(&self) -> usize {
        self.members
            .iter()
            .filter(|member| member.minutes == 0)
            .count()
    }

    /// Returns one row per member.
    pub fn csv(&self, period: Period) -> String {
        let mut rows = vec![["メンバー", "開始日", "終了日", "分数"].map(str::to_owned)];
        rows.extend(self.members.iter().map(|member| {
            [
                text(&member.name),
                period.from.to_string(),
                period.to.to_string(),
                member.minutes.to_string(),
            ]
        }));
        csv(&rows)
    }
}

/// Returns every entry in the period, one per row, by work date.
///
/// Check [`can_export`] first.
pub async fn entries_csv(cx: &Cx, period: Period) -> Result<String> {
    let entries = TimeEntry::filter(TimeEntry::fields().work_date().ge(period.from))
        .filter(TimeEntry::fields().work_date().le(period.to))
        .include(TimeEntry::fields().member())
        .include(TimeEntry::fields().project().product())
        .order_by((
            TimeEntry::fields().work_date().asc(),
            TimeEntry::fields().id().asc(),
        ))
        .exec(&mut db(cx))
        .await?;

    let mut rows = vec![
        [
            "作業日",
            "メンバー",
            "プロダクト",
            "プロジェクト番号",
            "プロジェクト",
            "資産計上区分",
            "分数",
            "メモ",
        ]
        .map(str::to_owned),
    ];
    rows.extend(entries.iter().map(|entry| {
        let project = entry.project.get();
        [
            entry.work_date.to_string(),
            text(&entry.member.get().name),
            text(&project.product.get().name),
            project.id.to_string(),
            text(&project.name),
            capitalized_label(project.capitalized).to_owned(),
            entry.minutes.to_string(),
            text(&entry.note),
        ]
    }));
    Ok(csv(&rows))
}

/// Builds a CSV file as in RFC 4180. The byte order mark tells Excel that it is UTF-8.
fn csv<const N: usize>(rows: &[[String; N]]) -> String {
    let mut csv = "\u{feff}".to_owned();
    for row in rows {
        csv.push_str(&row.each_ref().map(|value| quote(value)).join(","));
        csv.push_str("\r\n");
    }
    csv
}

/// Returns free text that spreadsheets do not run as a formula. A leading `'` is added to
/// text that starts with a character OWASP lists for CSV injection. The full-width ones
/// can start a formula in Japanese environments.
fn text(value: &str) -> String {
    const FORMULA_STARTS: [char; 11] =
        ['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];
    if value.starts_with(FORMULA_STARTS) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

/// Quotes a value that would otherwise break its row.
fn quote(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_include_a_single_day() {
        let period = Period::parse("2026-12-01", "2026-12-01").unwrap();
        assert_eq!(period.from, period.to);
        assert!(Period::parse("2026-11-30", "2026-12-01").is_ok());
    }

    #[test]
    fn unusable_periods_are_rejected() {
        for (from, to) in [
            ("", "2026-12-01"),
            ("2026-12-01", ""),
            ("2026-11-31", "2026-12-01"),
            ("2026-12-01", "abc"),
            ("2026-12-02", "2026-12-01"),
        ] {
            assert!(Period::parse(from, to).is_err(), "{from:?} to {to:?}");
        }
    }

    #[test]
    fn this_month_starts_on_the_first_and_includes_today() {
        let period = Period::this_month();
        assert_eq!(period.from.day(), 1);
        assert!((period.from..=period.to).contains(&today()));
        assert_eq!(period.to.tomorrow().unwrap().day(), 1);
    }

    #[test]
    fn totals_include_members_without_time() {
        let member = |id, name: &str, minutes| MemberTotal {
            id,
            name: name.to_owned(),
            minutes,
        };
        let totals = Totals {
            members: vec![member(2, "=佐藤", 8535), member(1, "鈴木", 0)],
            undecided: 60,
        };
        assert_eq!(totals.total(), 8535);
        assert_eq!(totals.without_time(), 1);
        assert_eq!(
            totals.csv(Period::parse("2026-12-01", "2026-12-31").unwrap()),
            "\u{feff}メンバー,開始日,終了日,分数\r\n\
             '=佐藤,2026-12-01,2026-12-31,8535\r\n\
             鈴木,2026-12-01,2026-12-31,0\r\n"
        );
    }

    #[test]
    fn csv_quotes_only_values_that_need_it() {
        let rows = [["1", "照合"], ["2", "a,b"], ["3", "\"a\""], ["4", "a\nb"]]
            .map(|row| row.map(str::to_owned));
        assert_eq!(
            csv(&rows),
            "\u{feff}1,照合\r\n2,\"a,b\"\r\n3,\"\"\"a\"\"\"\r\n4,\"a\nb\"\r\n"
        );
    }

    #[test]
    fn text_that_starts_like_a_formula_gets_an_apostrophe() {
        for value in [
            "=1+1", "+1", "-1", "- 照合", "@a", "\ta", "\ra", "\na", "＝1", "＋1", "－1", "＠a",
        ] {
            assert_eq!(text(value), format!("'{value}"));
        }
        for value in [
            "", "照合", "a=1", "1+1", "a-b", "a@b", " =1", "'=1", "a\n=1", "ー",
        ] {
            assert_eq!(text(value), value);
        }
    }

    #[test]
    fn apostrophes_go_inside_the_quotes() {
        let rows = [[text("=1,\"a\"")], [text("\na")]];
        assert_eq!(csv(&rows), "\u{feff}\"'=1,\"\"a\"\"\"\r\n\"'\na\"\r\n");
    }
}
