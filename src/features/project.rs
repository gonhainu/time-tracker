//! Projects, the smallest unit that time is recorded against.

use serde::Serialize;
use toasty::stmt::Value;
use topcoat::{Result, context::Cx};

use super::product::Product;
use super::time_entry::TimeEntry;
use crate::db::db;

/// Work on one product. All of a project's time shares one accounting treatment, so work
/// that is treated differently belongs in separate projects.
#[derive(Debug, toasty::Model)]
#[unique(product_id, name)]
pub struct Project {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub product_id: u64,

    #[belongs_to(key = product_id, references = id)]
    pub product: toasty::Deferred<Product>,

    pub name: String,

    /// Whether the project's cost is capitalized as an asset. `None` until someone has
    /// decided.
    pub capitalized: Option<bool>,
}

/// What tells a project apart: its number, which is its id, and the names of its product and
/// itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectLabel {
    pub id: u64,
    pub product: String,
    pub name: String,
}

impl ProjectLabel {
    /// The product and project names, such as `会計システム / 月次締め`.
    pub fn names(&self) -> String {
        format!("{} / {}", self.product, self.name)
    }
}

/// A project with its product's name and its total recorded time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: u64,
    pub product_id: u64,
    pub product_name: String,
    pub name: String,
    pub capitalized: Option<bool>,
    pub minutes: i64,
}

impl Project {
    /// The project's label. Its product must be loaded.
    pub fn label(&self) -> ProjectLabel {
        ProjectLabel {
            id: self.id,
            product: self.product.get().name.clone(),
            name: self.name.clone(),
        }
    }

    /// Returns every project with its product loaded, by product and project name.
    pub async fn list(cx: &Cx) -> Result<Vec<Project>> {
        let mut projects = Project::all()
            .include(Project::fields().product())
            .exec(&mut db(cx))
            .await?;
        projects.sort_by(|a, b| {
            let key =
                |project: &Project| (project.product.get().name.clone(), project.name.clone());
            key(a).cmp(&key(b))
        });
        Ok(projects)
    }

    /// Adds a project, or updates the one with the given id. The inner error is a
    /// message for the user.
    pub async fn save(
        cx: &Cx,
        id: Option<u64>,
        product_id: &str,
        name: &str,
        capitalized: &str,
    ) -> Result<std::result::Result<(), String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err("プロジェクト名を入力してください。".to_owned()));
        }
        let Some(capitalized) = parse_capitalized(capitalized) else {
            return Ok(Err("資産計上の区分を選んでください。".to_owned()));
        };

        let mut db = db(cx);
        let product = match product_id.parse::<u64>() {
            Ok(id) => Product::filter_by_id(id).first().exec(&mut db).await?,
            Err(_) => None,
        };
        let Some(product) = product else {
            return Ok(Err("プロダクトを選んでください。".to_owned()));
        };

        let same_name = Project::filter_by_product_id(product.id)
            .filter(Project::fields().name().eq(name))
            .first()
            .exec(&mut db)
            .await?;
        if same_name.is_some_and(|project| Some(project.id) != id) {
            return Ok(Err(
                "このプロダクトには同じ名前のプロジェクトがあります。".to_owned()
            ));
        }

        match id {
            None => {
                toasty::create!(Project {
                    product_id: product.id,
                    name,
                    capitalized,
                })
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
                    .product_id(product.id)
                    .name(name)
                    .capitalized(capitalized)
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

    /// Returns every project with its total time, by product and project name.
    ///
    /// Toasty 0.11 has no typed sum or grouping, so this is raw SQL.
    pub async fn summaries(cx: &Cx) -> Result<Vec<ProjectSummary>> {
        let rows = toasty::sql::query(
            "SELECT p.id, d.id, d.name, p.name, p.capitalized, \
                    COALESCE(SUM(t.minutes), 0)::BIGINT \
             FROM projects p \
             JOIN products d ON d.id = p.product_id \
             LEFT JOIN time_entries t ON t.project_id = p.id \
             GROUP BY p.id, d.id",
        )
        .exec(&mut db(cx))
        .await?;

        let mut summaries: Vec<_> = rows.into_iter().map(summary_from_row).collect();
        // Sorted here so the order matches `list`, whatever the database's collation.
        summaries.sort_by(|a, b| (&a.product_name, &a.name).cmp(&(&b.product_name, &b.name)));
        Ok(summaries)
    }
}

/// Reads a row of the query in [`Project::summaries`].
fn summary_from_row(row: Value) -> ProjectSummary {
    let Value::Record(row) = row else {
        panic!("a query row is a record, got {row:?}");
    };
    match &row[..] {
        [
            Value::I64(id),
            Value::I64(product_id),
            Value::String(product_name),
            Value::String(name),
            capitalized,
            Value::I64(minutes),
        ] => ProjectSummary {
            id: id.cast_unsigned(),
            product_id: product_id.cast_unsigned(),
            product_name: product_name.clone(),
            name: name.clone(),
            capitalized: match capitalized {
                Value::Bool(capitalized) => Some(*capitalized),
                _ => None,
            },
            minutes: *minutes,
        },
        row => panic!("unexpected column types: {row:?}"),
    }
}

/// The form values for each capitalization choice, with their labels.
pub const CAPITALIZED_CHOICES: [(&str, &str); 3] =
    [("undecided", "未判定"), ("yes", "対象"), ("no", "対象外")];

/// The form value for a capitalization choice.
pub fn capitalized_value(capitalized: Option<bool>) -> &'static str {
    match capitalized {
        None => "undecided",
        Some(true) => "yes",
        Some(false) => "no",
    }
}

/// The label for a capitalization choice.
pub fn capitalized_label(capitalized: Option<bool>) -> &'static str {
    let value = capitalized_value(capitalized);
    CAPITALIZED_CHOICES
        .iter()
        .find(|(choice, _)| *choice == value)
        .map_or("", |(_, label)| label)
}

/// Parses a form value. The outer `None` means it is not one of the choices.
#[allow(clippy::option_option)]
fn parse_capitalized(value: &str) -> Option<Option<bool>> {
    [None, Some(true), Some(false)]
        .into_iter()
        .find(|choice| capitalized_value(*choice) == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalization_choices_round_trip() {
        for choice in [None, Some(true), Some(false)] {
            assert_eq!(parse_capitalized(capitalized_value(choice)), Some(choice));
        }
        assert_eq!(parse_capitalized(""), None);
        assert_eq!(capitalized_label(Some(true)), "対象");
        assert_eq!(capitalized_label(None), "未判定");
    }
}
