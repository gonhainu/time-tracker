//! Projects, and the return on investment calculated from their recorded time.

use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::time_entry::TimeEntry;
use crate::db::db;

/// The largest effect amount accepted, which keeps the ROI arithmetic far from overflow.
const MAX_EFFECT_YEN: i64 = 1_000_000_000_000;

/// The largest hourly rate accepted.
const MAX_HOURLY_RATE_YEN: i64 = 1_000_000;

/// Something people spend time on.
#[derive(Debug, toasty::Model)]
pub struct Project {
    #[key]
    #[auto]
    pub id: u64,

    #[unique]
    pub name: String,

    /// What the project returns, in yen. `None` when it is unknown or, as for internal
    /// work, does not apply.
    pub effect_yen: Option<i64>,
}

/// A project with its total recorded time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: u64,
    pub name: String,
    pub effect_yen: Option<i64>,
    pub minutes: i64,
}

impl Project {
    /// Returns every project, oldest first.
    pub async fn list(cx: &Cx) -> Result<Vec<Project>> {
        let projects = Project::all()
            .order_by(Project::fields().id().asc())
            .exec(&mut db(cx))
            .await?;
        Ok(projects)
    }

    /// Adds a project, or updates the one with the given id. The inner error is a
    /// message for the user.
    pub async fn save(
        cx: &Cx,
        id: Option<u64>,
        name: &str,
        effect: &str,
    ) -> Result<std::result::Result<(), String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err("プロジェクト名を入力してください。".to_owned()));
        }
        let effect_yen = match parse_effect(effect) {
            Ok(effect_yen) => effect_yen,
            Err(message) => return Ok(Err(message)),
        };

        let mut db = db(cx);
        let same_name = Project::filter_by_name(name).first().exec(&mut db).await?;
        if same_name.is_some_and(|project| Some(project.id) != id) {
            return Ok(Err("同じ名前のプロジェクトがあります。".to_owned()));
        }

        match id {
            None => {
                toasty::create!(Project { name, effect_yen })
                    .exec(&mut db)
                    .await?;
            }
            Some(id) => {
                let Some(mut project) = Project::filter_by_id(id).first().exec(&mut db).await?
                else {
                    return Ok(Err("プロジェクトが見つかりません。".to_owned()));
                };
                project
                    .update()
                    .name(name)
                    .effect_yen(effect_yen)
                    .exec(&mut db)
                    .await?;
            }
        }
        Ok(Ok(()))
    }

    /// Removes a project that has no recorded time. The inner error is a message for the
    /// user.
    pub async fn remove(cx: &Cx, id: u64) -> Result<std::result::Result<(), String>> {
        let mut db = db(cx);
        let entry = TimeEntry::filter_by_project_id(id)
            .first()
            .exec(&mut db)
            .await?;
        if entry.is_some() {
            return Ok(Err(
                "工数が記録されているプロジェクトは削除できません。".to_owned()
            ));
        }
        Project::filter_by_id(id).delete().exec(&mut db).await?;
        Ok(Ok(()))
    }

    /// Returns every project with its total time, oldest first.
    ///
    /// Toasty 0.11 has no typed sum or grouping, so this is raw SQL.
    pub async fn summaries(cx: &Cx) -> Result<Vec<ProjectSummary>> {
        let rows = toasty::sql::query(
            "SELECT p.id, p.name, p.effect_yen, COALESCE(SUM(t.minutes), 0)::BIGINT \
             FROM projects p LEFT JOIN time_entries t ON t.project_id = p.id \
             GROUP BY p.id ORDER BY p.id",
        )
        .exec(&mut db(cx))
        .await?;

        Ok(rows.into_iter().map(summary_from_row).collect())
    }
}

/// Reads a row of the query in [`Project::summaries`].
fn summary_from_row(row: Value) -> ProjectSummary {
    let Value::Record(mut row) = row else {
        panic!("a query row is a record, got {row:?}");
    };
    match (row[0].take(), row[1].take(), row[2].take(), row[3].take()) {
        (Value::I64(id), Value::String(name), effect, Value::I64(minutes)) => ProjectSummary {
            id: id.cast_unsigned(),
            name,
            effect_yen: match effect {
                Value::I64(effect) => Some(effect),
                _ => None,
            },
            minutes,
        },
        row => panic!("unexpected column types: {row:?}"),
    }
}

impl ProjectSummary {
    /// The cost of the recorded time, rounded to the nearest yen.
    pub fn cost_yen(&self, hourly_rate_yen: i64) -> i64 {
        (self.minutes * hourly_rate_yen + 30) / 60
    }

    /// (effect - cost) / cost in percent, or `None` when either side is missing.
    pub fn roi_percent(&self, hourly_rate_yen: i64) -> Option<f64> {
        let cost = self.cost_yen(hourly_rate_yen);
        let effect = self.effect_yen?;
        #[allow(clippy::cast_precision_loss)]
        (cost > 0).then(|| (effect - cost) as f64 / cost as f64 * 100.0)
    }
}

/// Parses an optional amount in yen. Blank means unknown.
fn parse_effect(input: &str) -> std::result::Result<Option<i64>, String> {
    let input = super::normalize_number(input);
    if input.is_empty() {
        return Ok(None);
    }
    match input.parse() {
        Ok(yen) if (0..=MAX_EFFECT_YEN).contains(&yen) => Ok(Some(yen)),
        _ => Err("効果額は0以上1兆以下の整数(円)で入力してください。".to_owned()),
    }
}

/// Parses an hourly rate in yen, or returns `None` if it is not a usable rate.
pub fn parse_hourly_rate(input: &str) -> Option<i64> {
    super::normalize_number(input)
        .parse()
        .ok()
        .filter(|rate| (1..=MAX_HOURLY_RATE_YEN).contains(rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(effect_yen: Option<i64>, minutes: i64) -> ProjectSummary {
        ProjectSummary {
            id: 1,
            name: "A".to_owned(),
            effect_yen,
            minutes,
        }
    }

    #[test]
    fn roi_compares_the_effect_with_the_cost() {
        // 10 hours at 5,000 yen cost 50,000 yen.
        assert_eq!(summary(Some(80_000), 600).cost_yen(5_000), 50_000);
        assert_eq!(summary(Some(80_000), 600).roi_percent(5_000), Some(60.0));
        assert_eq!(summary(Some(25_000), 600).roi_percent(5_000), Some(-50.0));
        assert_eq!(summary(Some(0), 600).roi_percent(5_000), Some(-100.0));
    }

    #[test]
    fn roi_needs_an_effect_and_a_cost() {
        assert_eq!(summary(None, 600).roi_percent(5_000), None);
        assert_eq!(summary(Some(80_000), 0).roi_percent(5_000), None);
    }

    #[test]
    fn effects_are_optional_whole_yen() {
        assert_eq!(parse_effect(" "), Ok(None));
        assert_eq!(parse_effect("1,200,000"), Ok(Some(1_200_000)));
        assert_eq!(parse_effect("１２０"), Ok(Some(120)));
        assert!(parse_effect("-1").is_err());
        assert!(parse_effect("1.5").is_err());
        assert!(parse_effect("9999999999999").is_err());
    }

    #[test]
    fn hourly_rates_are_positive() {
        assert_eq!(parse_hourly_rate("5,000"), Some(5_000));
        assert_eq!(parse_hourly_rate("0"), None);
        assert_eq!(parse_hourly_rate(""), None);
    }
}
