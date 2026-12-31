//! One member's time in a month, by project and day.

use std::collections::BTreeMap;

use jiff::civil::Date;
use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::project::ProjectLabel;
use super::time_entry::is_weekend;
use crate::db::db;

/// The time in a month, with one row for every project that has some.
#[derive(Debug, PartialEq, Eq)]
pub struct Month {
    pub days: Vec<Date>,
    /// By product and project name.
    pub projects: Vec<ProjectMonth>,
}

/// One project's minutes on each day of the month.
#[derive(Debug, PartialEq, Eq)]
pub struct ProjectMonth {
    pub project: ProjectLabel,
    pub minutes: Vec<i64>,
}

impl ProjectMonth {
    pub fn total(&self) -> i64 {
        self.minutes.iter().sum()
    }
}

impl Month {
    /// Adds up a member's time in the month of `day`.
    ///
    /// Toasty 0.11 has no typed sum or grouping, so this is raw SQL.
    pub async fn load(cx: &Cx, member_id: u64, day: Date) -> Result<Month> {
        let rows = toasty::sql::query(
            "SELECT p.id, d.name, p.name, t.work_date, SUM(t.minutes)::BIGINT \
             FROM time_entries t \
             JOIN projects p ON p.id = t.project_id \
             JOIN products d ON d.id = p.product_id \
             WHERE t.member_id = $1 AND t.work_date BETWEEN $2 AND $3 \
             GROUP BY p.id, d.id, t.work_date",
        )
        .bind(member_id.cast_signed())
        .bind(day.first_of_month())
        .bind(day.last_of_month())
        .exec(&mut db(cx))
        .await?;
        Ok(Month::new(day, rows.into_iter().map(cell_from_row)))
    }

    fn new(day: Date, cells: impl Iterator<Item = (ProjectLabel, Date, i64)>) -> Month {
        let days: Vec<Date> = day
            .first_of_month()
            .series(jiff::ToSpan::days(1))
            .take(usize::from(day.days_in_month().unsigned_abs()))
            .collect();
        // Sorted here so the order matches the other lists, whatever the database's collation.
        let mut projects = BTreeMap::new();
        for (project, day, minutes) in cells {
            let key = (project.product.clone(), project.name.clone());
            let row = projects.entry(key).or_insert_with(|| ProjectMonth {
                project,
                minutes: vec![0; days.len()],
            });
            row.minutes[usize::from(day.day().unsigned_abs()) - 1] += minutes;
        }
        Month {
            days,
            projects: projects.into_values().collect(),
        }
    }

    /// The minutes on each day, over all projects.
    pub fn day_totals(&self) -> Vec<i64> {
        (0..self.days.len())
            .map(|day| self.projects.iter().map(|row| row.minutes[day]).sum())
            .collect()
    }

    pub fn total(&self) -> i64 {
        self.projects.iter().map(ProjectMonth::total).sum()
    }
}

/// Whether a day without time looks forgotten: a weekday that has passed.
pub fn looks_forgotten(day: Date, minutes: i64, today: Date) -> bool {
    minutes == 0 && day < today && !is_weekend(day)
}

/// Reads a row of the query in [`Month::load`].
fn cell_from_row(row: Value) -> (ProjectLabel, Date, i64) {
    let Value::Record(row) = row else {
        panic!("a query row is a record, got {row:?}");
    };
    match &row[..] {
        [
            Value::I64(id),
            Value::String(product),
            Value::String(name),
            Value::Date(day),
            Value::I64(minutes),
        ] => (
            ProjectLabel {
                id: id.cast_unsigned(),
                product: product.clone(),
                name: name.clone(),
            },
            *day,
            *minutes,
        ),
        _ => panic!("unexpected column types"),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn project(id: u64, product: &str, name: &str) -> ProjectLabel {
        ProjectLabel {
            id,
            product: product.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn adds_up_by_project_and_day() {
        let payroll = project(1, "給与", "保守");
        let accounting = project(2, "会計", "保守");
        let month = Month::new(
            date(2028, 2, 15),
            [
                (payroll.clone(), date(2028, 2, 1), 60),
                (accounting.clone(), date(2028, 2, 1), 30),
                (payroll.clone(), date(2028, 2, 29), 15),
            ]
            .into_iter(),
        );

        assert_eq!(month.days.len(), 29);
        assert_eq!(month.days[28], date(2028, 2, 29));
        let rows: Vec<_> = month
            .projects
            .iter()
            .map(|row| (&row.project, row.total()))
            .collect();
        assert_eq!(rows, [(&accounting, 30), (&payroll, 75)]);
        assert_eq!(month.day_totals()[0], 90);
        assert_eq!(month.day_totals()[1], 0);
        assert_eq!(month.day_totals()[28], 15);
        assert_eq!(month.total(), 105);
    }

    #[test]
    fn only_passed_weekdays_look_forgotten() {
        let today = date(2026, 12, 30);
        assert!(looks_forgotten(date(2026, 12, 29), 0, today));
        assert!(!looks_forgotten(date(2026, 12, 29), 1, today));
        assert!(!looks_forgotten(date(2026, 12, 27), 0, today));
        assert!(!looks_forgotten(today, 0, today));
        assert!(!looks_forgotten(date(2026, 12, 31), 0, today));
    }
}
