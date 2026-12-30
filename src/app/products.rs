use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    runtime::{Event, Signal, procedure, shard, signal},
    view::{View, attributes, component, view},
};

use super::page_shell;
use super::registration::{NEW, ROW_BUTTON, delete_dialog, form_end, list_failure};
use crate::components::button::{ButtonVariant, button};
use crate::components::field::field;
use crate::components::input::input;
use crate::components::table::table;
use crate::features::product::Product;

#[page(with(Metadata::new().title("プロダクト | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    // Increased after every change, so the list renders again.
    let revision = signal(cx, || 0u32);
    // What the dialog asks about, and why it cannot be deleted.
    let target = signal(cx, || 0u64);
    let target_name = signal(cx, String::new);
    let refusal = signal(cx, String::new);

    Ok(view! {
        page_shell(
            title: "プロダクト",
            list_failure()
            product_list(
                revision: revision.clone(),
                target: target.clone(),
                target_name: target_name.clone(),
                refusal: refusal.clone()
            )
            delete_dialog(
                title: "このプロダクトを削除しますか",
                name: target_name,
                refusal: refusal.clone(),
                button(
                    variant: ButtonVariant::Destructive,
                    attrs: attributes! {
                        type="button"
                        :hidden=$(!refusal.get().is_empty())
                        @click=$(async |_e: Event| {
                            let problem = remove_product(target.get()).await;
                            if problem.is_some() {
                                refusal.set(problem.unwrap());
                            } else {
                                revision.increment();
                                // Last, because the code that follows raw JavaScript is taken for a call.
                                raw!("document.querySelector('#delete').close()", ());
                            }
                        })
                    },
                    "削除する"
                )
            )
        )
    })
}

/// The button or form for a new product, and every product. Rendered on the server again whenever
/// `revision` or `editing` changes.
#[shard]
pub async fn product_list(
    cx: &Cx,
    revision: Signal<u32>,
    target: Signal<u64>,
    target_name: Signal<String>,
    refusal: Signal<String>,
) -> Result<impl View> {
    // Which form is open. See `NEW`.
    let editing = signal(cx, String::new);
    let name = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Reading these on the server makes the list depend on them.
    let _ = revision.get();
    let open = editing.get();
    let products = Product::list(cx).await?;

    Ok(view! {
        <div class="mt-6">
            if open == NEW {
                <section
                    class="rounded-8 border border-border p-4 sm:p-6"
                    aria-labelledby="new-heading"
                >
                    <h2 id="new-heading" class="mb-4 text-std-20B-150">
                        "プロダクトを登録する"
                    </h2>
                    product_form(
                        id: 0,

                        revision: revision.clone(),
                        editing: editing.clone(),
                        name: name.clone(),
                        error: error.clone()
                    )
                </section>
            } else {
                button(
                    attrs: attributes! {
                        id="register"
                        type="button"
                        @click=$(|_e: Event| {
                            name.set("".to_owned());
                            error.set("".to_owned());
                            editing.set("new".to_owned());
                        })
                    },
                    "登録する"
                )
            }
        </div>
        if products.is_empty() {
            <p class="mt-6">"まだプロダクトの登録がありません。"</p>
        } else {
            table(
                attrs: attributes! { class="mt-6" },
                <thead>
                    <tr>
                        <th scope="col">"プロダクト"</th>
                        <th scope="col"><span class="sr-only">"操作"</span></th>
                    </tr>
                </thead>
                <tbody>
                    for product in products {
                        // Browser code can only capture plain values.
                        let id = product.id;
                        let key = id.to_string();
                        let product_name = product.name.clone();
                        if open == key {
                            <tr id=(format!("product-{id}-form"))>
                                <td colspan="2" class="py-5!">
                                    product_form(
                                        id: id,

                                        revision: revision.clone(),
                                        editing: editing.clone(),
                                        name: name.clone(),
                                        error: error.clone()
                                    )
                                </td>
                            </tr>
                        } else {
                            let deleted_name = product.name.clone();
                            <tr id=(format!("product-{id}"))>
                                <td class="max-sm:font-bold">(&product.name)</td>
                                <td class="sm:text-right whitespace-nowrap">
                                    button(
                                        variant: ButtonVariant::Outline,
                                        size: ROW_BUTTON,
                                        attrs: attributes! {
                                            id=(format!("edit-{id}"))
                                            type="button"
                                            @click=$(|_e: Event| {
                                                name.set(product_name);
                                                error.set("".to_owned());
                                                editing.set(key);
                                            })
                                        },
                                        "修正"
                                    )
                                    " "
                                    button(
                                        variant: ButtonVariant::Ghost,
                                        size: ROW_BUTTON,
                                        attrs: attributes! {
                                            type="button"
                                            data-dialog="open"
                                            @click=$(|_e: Event| {
                                                target.set(id);
                                                target_name.set(deleted_name);
                                                refusal.set("".to_owned());
                                            })
                                        },
                                        "削除"
                                    )
                                </td>
                            </tr>
                        }
                    }
                </tbody>
            )
        }
    })
}

/// The form for a product, or for a new one if `id` is 0.
#[component]
async fn product_form(
    cx: &Cx,
    id: u64,
    revision: Signal<u32>,
    editing: Signal<String>,
    name: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    Ok(view! {
        <form
            class="grid gap-6"
            autocomplete="off"
            @submit=$(async |e: Event| {
                e.prevent_default();
                let problem = save_product(id, name.get()).await;
                if problem.is_some() {
                    error.set(problem.unwrap());
                } else {
                    editing.set("".to_owned());
                    revision.increment();
                }
            })
        >
            field(
                id: "name",
                label: "プロダクト名",
                required: true,
                input(
                    attrs: attributes! {
                        id="name"
                        type="text"
                        name="name"
                        required=""
                        data-focus=""
                        aria-describedby="form-error"
                        :aria-invalid=$(if error.get().is_empty() {
                            "false"
                        } else {
                            "true"
                        })
                        :value=$(name.get())
                        @input=$(|e: Event| name.set(e.target.value))
                    }
                )
            )
            form_end(
                submit: if id == 0 { "登録" } else { "保存" },
                editing: editing.clone(),
                error: error.clone()
            )
        </form>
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
