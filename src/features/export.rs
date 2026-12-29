//! Recorded time as CSV, for calculations made outside the application.

use jiff::civil::Date;
use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::member::Member;
use super::project::capitalized_label;
use super::time_entry::{TimeEntry, today};
use crate::db::db;

/// The days to export, including both ends.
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
        let Ok(from) = from.parse::<Date>() else {
            return Err("開始日を正しく入力してください。".to_owned());
        };
        let Ok(to) = to.parse::<Date>() else {
            return Err("終了日を正しく入力してください。".to_owned());
        };
        if from > to {
            return Err("開始日は終了日以前の日付にしてください。".to_owned());
        }
        Ok(Period { from, to })
    }
}

/// Whether the user can export, which reveals everyone's time.
pub fn can_export(user: &Member) -> bool {
    user.can_enter_for_others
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

    // Names can change, so each comes with its id.
    let mut rows = vec![
        [
            "記録ID",
            "作業日",
            "メンバーID",
            "メンバー",
            "プロダクトID",
            "プロダクト",
            "プロジェクトID",
            "プロジェクト",
            "資産計上",
            "分",
            "メモ",
        ]
        .map(str::to_owned),
    ];
    rows.extend(entries.iter().map(|entry| {
        let project = entry.project.get();
        [
            entry.id.to_string(),
            entry.work_date.to_string(),
            entry.member_id.to_string(),
            entry.member.get().name.clone(),
            project.product_id.to_string(),
            project.product.get().name.clone(),
            project.id.to_string(),
            project.name.clone(),
            capitalized_label(project.capitalized).to_owned(),
            entry.minutes.to_string(),
            entry.note.clone(),
        ]
    }));
    Ok(csv(&rows))
}

/// Returns each member's total time in the period, one member per row. Members without
/// time are included with 0 minutes, because they may have forgotten to record it.
///
/// Check [`can_export`] first. Toasty 0.11 has no typed sum or grouping, so this is raw
/// SQL.
pub async fn member_totals_csv(cx: &Cx, period: Period) -> Result<String> {
    let totals = toasty::sql::query(
        "SELECT m.id, m.name, COALESCE(SUM(t.minutes), 0)::BIGINT \
         FROM members m \
         LEFT JOIN time_entries t \
             ON t.member_id = m.id AND t.work_date BETWEEN $1 AND $2 \
         GROUP BY m.id \
         ORDER BY m.id",
    )
    .bind(period.from)
    .bind(period.to)
    .exec(&mut db(cx))
    .await?;

    let mut rows = vec![["メンバーID", "メンバー", "開始日", "終了日", "分"].map(str::to_owned)];
    rows.extend(totals.into_iter().map(|row| {
        let Value::Record(row) = row else {
            panic!("a query row is a record, got {row:?}");
        };
        match &row[..] {
            [Value::I64(id), Value::String(name), Value::I64(minutes)] => [
                id.to_string(),
                name.clone(),
                period.from.to_string(),
                period.to.to_string(),
                minutes.to_string(),
            ],
            row => panic!("unexpected column types: {row:?}"),
        }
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
    fn csv_quotes_only_values_that_need_it() {
        let rows = [
            ["1", "照合"],
            ["2", "a,b"],
            ["3", "\"a\""],
            ["4", "a\nb"],
            ["5", "=1+1"],
        ]
        .map(|row| row.map(str::to_owned));
        assert_eq!(
            csv(&rows),
            "\u{feff}1,照合\r\n2,\"a,b\"\r\n3,\"\"\"a\"\"\"\r\n4,\"a\nb\"\r\n5,=1+1\r\n"
        );
    }
}
