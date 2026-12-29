use topcoat::{
    Result,
    context::Cx,
    router::page,
    runtime::{Event, Signal, procedure, shard, signal},
    view::{View, attributes, view},
};

use super::site_nav;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::input::input;
use crate::features::product::Product;

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    // The product being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let name = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Increased after every change, so the table renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        <main class="mx-auto max-w-3xl px-4 py-10">
            site_nav()
            <h1 class="text-3xl font-semibold tracking-tight">"プロダクト"</h1>
            <form
                class="mt-6 grid gap-4"
                @submit=$(async |e: Event| {
                    e.prevent_default();
                    let problem = save_product(editing.get(), name.get()).await;
                    if problem.is_some() {
                        error.set(problem.unwrap());
                    } else {
                        error.set("".to_owned());
                        editing.set(0u64);
                        name.set("".to_owned());
                        revision.increment();
                    }
                })
            >
                <label class="grid gap-1 text-sm">
                    "プロダクト名"
                    input(
                        attrs: attributes! {
                            type="text"
                            name="name"
                            required=""
                            :value=$(name.get())
                            @input=$(|e: Event| name.set(e.target.value))
                        }
                    )
                </label>
                <p
                    class="text-sm text-destructive"
                    role="alert"
                    :hidden=$(error.get().is_empty())
                >
                    $(error.get())
                </p>
                <div class="flex gap-2">
                    button(
                        attrs: attributes! { type="submit" },
                        $(if editing.get() == 0u64 {
                            "登録"
                        } else {
                            "修正を保存"
                        })
                    )
                    button(
                        variant: ButtonVariant::Outline,
                        attrs: attributes! {
                            type="button"
                            :hidden=$(editing.get() == 0u64)
                            @click=$(|_e: Event| {
                                editing.set(0u64);
                                name.set("".to_owned());
                                error.set("".to_owned());
                            })
                        },
                        "修正をやめる"
                    )
                </div>
            </form>
            product_table(
                revision: revision,
                editing: editing.clone(),
                name: name,
                error: error
            )
        </main>
    })
}

/// Every product, rendered on the server again whenever `revision` changes. The other
/// signals are the form's.
#[shard]
pub async fn product_table(
    cx: &Cx,
    revision: Signal<u32>,
    editing: Signal<u64>,
    name: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    // Reading the revision on the server makes the table depend on it.
    let _ = revision.get();
    let products = Product::list(cx).await?;

    Ok(view! {
        if products.is_empty() {
            <p class="mt-8">"まだプロダクトがありません。"</p>
        } else {
            <table class="mt-8 w-full text-left text-sm">
                <thead>
                    <tr class="border-b border-border">
                        <th class="py-2 pr-3 font-medium">"プロダクト"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    for product in products {
                        // Browser code can only capture plain values.
                        let id = product.id;
                        let product_name = product.name.clone();
                        <tr id=(format!("product-{id}")) class="border-b border-border">
                            <td class="py-2 pr-3">(&product_name)</td>
                            <td class="py-2 text-right whitespace-nowrap">
                                button(
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(|_e: Event| {
                                            editing.set(id);
                                            name.set(product_name);
                                            error.set("".to_owned());
                                        })
                                    },
                                    "修正"
                                )
                                " "
                                button(
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(async |_e: Event| {
                                            let problem = remove_product(id).await;
                                            if problem.is_some() {
                                                error.set(problem.unwrap());
                                            } else {
                                                error.set("".to_owned());
                                                if editing.get() == id {
                                                    editing.set(0u64);
                                                }
                                                revision.increment();
                                            }
                                        })
                                    },
                                    "削除"
                                )
                            </td>
                        </tr>
                    }
                </tbody>
            </table>
        }
    })
}

/// Adds a product, or renames the one with the given id if it is not 0. Returns a
/// message for the user if the input cannot be saved.
#[procedure]
pub async fn save_product(cx: &Cx, id: u64, name: String) -> Result<Option<String>> {
    let id = (id != 0).then_some(id);
    Ok(Product::save(cx, id, &name).await?.err())
}

/// Removes a product that has no projects. Returns a message for the user if it has some.
#[procedure]
pub async fn remove_product(cx: &Cx, id: u64) -> Result<Option<String>> {
    Ok(Product::remove(cx, id).await?.err())
}
