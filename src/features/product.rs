//! Products, which group projects.

use topcoat::{Result, context::Cx};

use super::project::Project;
use crate::db::db;

/// Something the organization builds or runs, worked on through projects.
#[derive(Debug, toasty::Model)]
pub struct Product {
    #[key]
    #[auto]
    pub id: u64,

    #[unique]
    pub name: String,
}

impl Product {
    /// Returns every product by name.
    pub async fn list(cx: &Cx) -> Result<Vec<Product>> {
        let products = Product::all()
            .order_by(Product::fields().name().asc())
            .exec(&mut db(cx))
            .await?;
        Ok(products)
    }

    /// Adds a product, or renames the one with the given id. The inner error is a message
    /// for the user.
    pub async fn save(
        cx: &Cx,
        id: Option<u64>,
        name: &str,
    ) -> Result<std::result::Result<(), String>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Err("プロダクト名を入力してください。".to_owned()));
        }

        let mut db = db(cx);
        let same_name = Product::filter_by_name(name).first().exec(&mut db).await?;
        if same_name.is_some_and(|product| Some(product.id) != id) {
            return Ok(Err("同じ名前のプロダクトがあります。".to_owned()));
        }

        match id {
            None => {
                toasty::create!(Product { name }).exec(&mut db).await?;
            }
            Some(id) => {
                let Some(mut product) = Product::filter_by_id(id).first().exec(&mut db).await?
                else {
                    return Ok(Err("プロダクトが見つかりません。".to_owned()));
                };
                product.update().name(name).exec(&mut db).await?;
            }
        }
        Ok(Ok(()))
    }

    /// Removes a product that has no projects. The inner error is a message for the user.
    pub async fn remove(cx: &Cx, id: u64) -> Result<std::result::Result<(), String>> {
        let mut db = db(cx);
        let project = Project::filter_by_product_id(id)
            .first()
            .exec(&mut db)
            .await?;
        if project.is_some() {
            return Ok(Err(
                "プロジェクトがあるプロダクトは削除できません。".to_owned()
            ));
        }
        Product::filter_by_id(id).delete().exec(&mut db).await?;
        Ok(Ok(()))
    }
}
