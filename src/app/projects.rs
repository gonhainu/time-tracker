use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    runtime::{Event, Signal, procedure, shard, signal},
    view::{View, attributes, view},
};

use super::page_shell;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::field::field;
use crate::components::input::input;
use crate::components::select::select;
use crate::components::table::table;
use crate::features::product::Product;
use crate::features::project::{
    CAPITALIZED_CHOICES, Project, capitalized_label, capitalized_value,
};
use crate::features::time_entry::format_minutes;

#[page(with(Metadata::new().title("プロジェクト | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let products = Product::list(cx).await?;

    // The project being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let name = signal(cx, String::new);
    let product = signal(cx, String::new);
    // The form returns to this choice after saving.
    let undecided = capitalized_value(None).to_owned();
    let capitalized = signal(cx, || capitalized_value(None).to_owned());
    let error = signal(cx, String::new);
    // Increased after every change, so the table renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        page_shell(
            title: "プロジェクト",
            <form
                class="mt-8 grid gap-6 sm:grid-cols-2"
                @submit=$(async |e: Event| {
                    e.prevent_default();
                    let problem = save_project(
                        editing.get(),
                        product.get(),
                        name.get(),
                        capitalized.get(),
                    ).await;
                    if problem.is_some() {
                        error.set(problem.unwrap());
                    } else {
                        error.set("".to_owned());
                        editing.set(0u64);
                        name.set("".to_owned());
                        capitalized.set(undecided.clone());
                        revision.increment();
                    }
                })
            >
                field(
                    id: "product",
                    label: "プロダクト",
                    required: true,
                    select(
                        attrs: attributes! {
                            id="product"
                            name="product"
                            required=""
                            :value=$(product.get())
                            @change=$(|e: Event| product.set(e.target.value))
                        },
                        <option value="">"選択してください"</option>
                        for item in &products {
                            <option value=(item.id.to_string())>(&item.name)</option>
                        }
                    )
                )
                field(
                    id: "name",
                    label: "プロジェクト名",
                    required: true,
                    input(
                        attrs: attributes! {
                            id="name"
                            type="text"
                            name="name"
                            required=""
                            :value=$(name.get())
                            @input=$(|e: Event| name.set(e.target.value))
                        }
                    )
                )
                field(
                    id: "capitalized",
                    label: "資産計上",
                    required: false,
                    select(
                        attrs: attributes! {
                            id="capitalized"
                            name="capitalized"
                            :value=$(capitalized.get())
                            @change=$(|e: Event| capitalized.set(e.target.value))
                        },
                        for (value, label) in CAPITALIZED_CHOICES {
                            <option value=(value)>(label)</option>
                        }
                    )
                )
                <p
                    class="error-text sm:col-span-2"
                    role="alert"
                    :hidden=$(error.get().is_empty())
                >
                    $(error.get())
                </p>
                <div class="flex gap-2 sm:col-span-2">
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
                                capitalized.set(undecided.clone());
                                error.set("".to_owned());
                            })
                        },
                        "修正をやめる"
                    )
                </div>
            </form>
            <h2 class="mt-12">"プロジェクト別の工数"</h2>
            project_table(
                revision: revision,
                editing: editing.clone(),
                name: name.clone(),
                product: product.clone(),
                capitalized: capitalized.clone(),
                error: error
            )
        )
    })
}

/// Every project's total time, rendered on the server again whenever `revision` changes. The other signals are the form's.
#[shard]
pub async fn project_table(
    cx: &Cx,
    revision: Signal<u32>,
    editing: Signal<u64>,
    name: Signal<String>,
    product: Signal<String>,
    capitalized: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    // Reading the revision on the server makes the table depend on it.
    let _ = revision.get();
    let projects = Project::summaries(cx).await?;

    Ok(view! {
        if projects.is_empty() {
            <p class="mt-4">"まだプロジェクトがありません。"</p>
        } else {
            table(
                attrs: attributes! { class="mt-4" },
                <thead>
                    <tr>
                        <th scope="col">"プロダクト"</th>
                        <th scope="col">"プロジェクト"</th>
                        <th scope="col">"資産計上"</th>
                        <th scope="col" class="text-right">"工数"</th>
                        <th scope="col"><span class="sr-only">"操作"</span></th>
                    </tr>
                </thead>
                <tbody>
                    for project in projects {
                        // Browser code can only capture plain values.
                        let id = project.id;
                        let project_name = project.name.clone();
                        let project_product = project.product_id.to_string();
                        let project_capitalized = capitalized_value(project.capitalized).to_owned(

                        );
                        <tr id=(format!("project-{id}"))>
                            <td>(&project.product_name)</td>
                            <td>(&project_name)</td>
                            <td class="whitespace-nowrap">
                                (capitalized_label(project.capitalized))
                            </td>
                            <td class="text-right tabular-nums">
                                (format_minutes(project.minutes))
                            </td>
                            <td class="text-right whitespace-nowrap">
                                button(
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(|_e: Event| {
                                            editing.set(id);
                                            name.set(project_name);
                                            product.set(project_product);
                                            capitalized.set(project_capitalized);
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
                                            let problem = remove_project(id).await;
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
            )
            <p class="mt-3 text-muted-foreground">
                "資産計上の区分はプロジェクトの工数すべてに適用されます。\
                 扱いが異なる作業は、プロジェクトを分けてください。"
            </p>
        }
    })
}

/// Adds a project, or updates the one with the given id if it is not 0.
/// Returns a message for the user if the input cannot be saved.
#[procedure]
pub async fn save_project(
    cx: &Cx,
    id: u64,
    product: String,
    name: String,
    capitalized: String,
) -> Result<Option<String>> {
    let id = (id != 0).then_some(id);
    Ok(Project::save(cx, id, &product, &name, &capitalized)
        .await?
        .err())
}

/// Removes a project that has no recorded time. Returns a message for the user if it
/// has some.
#[procedure]
pub async fn remove_project(cx: &Cx, id: u64) -> Result<Option<String>> {
    Ok(Project::remove(cx, id).await?.err())
}
