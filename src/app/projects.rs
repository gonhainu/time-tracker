use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{href, page},
    runtime::{Event, Signal, procedure, shard, signal},
    view::{View, attributes, component, view},
};

use super::registration::{NEW, ROW_BUTTON, delete_dialog, form_end, list_failure};
use super::{page_shell, products};
use crate::components::button::{ButtonSize, ButtonVariant, button, button_variants};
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
    // Increased after every change, so the list renders again.
    let revision = signal(cx, || 0u32);
    // What the dialog asks about, and why it cannot be deleted.
    let target = signal(cx, || 0u64);
    let target_name = signal(cx, String::new);
    let refusal = signal(cx, String::new);

    Ok(view! {
        page_shell(
            title: "プロジェクト",
            list_failure()
            project_list(
                revision: revision.clone(),
                target: target.clone(),
                target_name: target_name.clone(),
                refusal: refusal.clone()
            )
            delete_dialog(
                title: "このプロジェクトを削除しますか",
                name: target_name,
                refusal: refusal.clone(),
                button(
                    variant: ButtonVariant::Destructive,
                    attrs: attributes! {
                        type="button"
                        :hidden=$(!refusal.get().is_empty())
                        @click=$(async |_e: Event| {
                            let problem = remove_project(target.get()).await;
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

/// The button or form for a new project, and every project. Rendered on the server again whenever
/// `revision` or `editing` changes.
#[shard]
pub async fn project_list(
    cx: &Cx,
    revision: Signal<u32>,
    target: Signal<u64>,
    target_name: Signal<String>,
    refusal: Signal<String>,
) -> Result<impl View> {
    // Which form is open. See `NEW`.
    let editing = signal(cx, String::new);
    let name = signal(cx, String::new);
    let product = signal(cx, String::new);
    let capitalized = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Reading these on the server makes the list depend on them.
    let _ = revision.get();
    let open = editing.get();
    let projects = Project::summaries(cx).await?;
    let no_products = Product::list(cx).await?.is_empty();
    let undecided = capitalized_value(None).to_owned();

    Ok(view! {
        <div class="mt-6">
            if open == NEW {
                <section
                    class="rounded-8 border border-border p-4 sm:p-6"
                    aria-labelledby="new-heading"
                >
                    <h2 id="new-heading" class="mb-4 text-std-20B-150">
                        "プロジェクトを登録する"
                    </h2>
                    project_form(
                        id: 0,
                        recorded: 0,
                        before: String::new(),
                        revision: revision.clone(),
                        editing: editing.clone(),
                        name: name.clone(),
                        product: product.clone(),
                        capitalized: capitalized.clone(),
                        error: error.clone()
                    )
                </section>
            } else {
                if no_products {
                    <p>
                        "プロジェクトを登録する前に、プロダクトを登録してください。"
                    </p>
                    <p class="mt-4">
                        <a
                            class=(button_variants(
                                ButtonVariant::Primary,
                                ButtonSize::Md,
                            ))
                            href=(href!(products::page))
                        >
                            "プロダクトを登録する"
                        </a>
                    </p>
                } else {
                    button(
                        attrs: attributes! {
                            id="register"
                            type="button"
                            @click=$(|_e: Event| {
                                name.set("".to_owned());
                                product.set("".to_owned());
                                capitalized.set(undecided);
                                error.set("".to_owned());
                                editing.set("new".to_owned());
                            })
                        },
                        "登録する"
                    )
                }
            }
        </div>
        if projects.is_empty() {
            <p class="mt-6">"まだプロジェクトの登録がありません。"</p>
        } else {
            table(
                attrs: attributes! { class="mt-6" },
                <thead>
                    <tr>
                        <th scope="col" class="text-right">"番号"</th>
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
                        let key = id.to_string();
                        let project_name = project.name.clone();
                        let project_product = project.product_id.to_string();
                        let project_capitalized = capitalized_value(project.capitalized).to_owned(

                        );
                        if open == key {
                            <tr id=(format!("project-{id}-form"))>
                                <td colspan="6" class="py-5!">
                                    project_form(
                                        id: id,
                                        recorded: project.minutes,
                                        before: capitalized_value(project.capitalized).to_owned(),
                                        revision: revision.clone(),
                                        editing: editing.clone(),
                                        name: name.clone(),
                                        product: product.clone(),
                                        capitalized: capitalized.clone(),
                                        error: error.clone()
                                    )
                                </td>
                            </tr>
                        } else {
                            let deleted_name = format!(
                                "{id} {} / {}",
                                project.product_name,
                                project.name,
                            );
                            <tr id=(format!("project-{id}"))>
                                <td class="text-right tabular-nums" data-label="番号">
                                    (id)
                                </td>
                                <td data-label="プロダクト">
                                    (&project.product_name)
                                </td>
                                <td
                                    data-label="プロジェクト"
                                    class="max-sm:font-bold"
                                >
                                    (&project.name)
                                </td>
                                <td data-label="資産計上" class="whitespace-nowrap">
                                    if project.capitalized.is_none() {
                                        <strong
                                            class="rounded-8 border border-current px-2 py-0.5"
                                        >
                                            (capitalized_label(None))
                                        </strong>
                                    } else {
                                        (capitalized_label(project.capitalized))
                                    }
                                </td>
                                <td data-label="工数" class="text-right tabular-nums">
                                    (format_minutes(project.minutes))
                                </td>
                                <td class="sm:text-right whitespace-nowrap">
                                    button(
                                        variant: ButtonVariant::Outline,
                                        size: ROW_BUTTON,
                                        attrs: attributes! {
                                            id=(format!("edit-{id}"))
                                            type="button"
                                            @click=$(|_e: Event| {
                                                name.set(project_name);
                                                product.set(project_product);
                                                capitalized.set(project_capitalized);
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
            <p class="mt-3 text-muted-foreground">
                "資産計上の区分はプロジェクトの工数すべてに適用されます。\
                 扱いが異なる作業は、プロジェクトを分けてください。"
            </p>
        }
    })
}

/// The form for a project, or for a new one if `id` is 0.
#[component]
async fn project_form(
    cx: &Cx,
    id: u64,
    /// The minutes recorded on the project, and its category before the change.
    recorded: i64,
    before: String,
    revision: Signal<u32>,
    editing: Signal<String>,
    name: Signal<String>,
    product: Signal<String>,
    capitalized: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    let choices = Product::list(cx).await?;
    Ok(view! {
        <form
            class="grid gap-6"
            autocomplete="off"
            @submit=$(async |e: Event| {
                e.prevent_default();
                let problem = save_project(
                    id,
                    product.get(),
                    name.get(),
                    capitalized.get(),
                ).await;
                if problem.is_some() {
                    error.set(problem.unwrap());
                } else {
                    editing.set("".to_owned());
                    revision.increment();
                }
            })
        >
            <div class="grid gap-6 sm:grid-cols-2">
                field(
                    id: "product",
                    label: "プロダクト",
                    required: true,
                    select(
                        attrs: attributes! {
                            id="product"
                            name="product"
                            data-focus=""
                            required=""
                            :value=$(product.get())
                            @change=$(|e: Event| product.set(e.target.value))
                        },
                        <option value="">"選択してください"</option>
                        for item in &choices {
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
                            aria-describedby="form-error"
                            :value=$(name.get())
                            @input=$(|e: Event| name.set(e.target.value))
                        }
                    )
                )
                field(
                    id: "capitalized",
                    label: "資産計上",
                    required: true,
                    support: Some(
                        "プロジェクトの工数すべてに適用されます。",
                    ),
                    select(
                        attrs: attributes! {
                            id="capitalized"
                            name="capitalized"
                            aria-describedby="capitalized-support capitalized-notice"
                            :value=$(capitalized.get())
                            @change=$(|e: Event| capitalized.set(e.target.value))
                        },
                        for (value, label) in CAPITALIZED_CHOICES {
                            <option value=(value)>(label)</option>
                        }
                    )
                )
            </div>
            <div id="capitalized-notice" role="status" class="contents">
                if recorded > 0 {
                    <p
                        class="rounded-8 border border-foreground p-4"
                        :hidden=$(capitalized.get() == before)
                    >
                        "このプロジェクトには "
                        (format_minutes(recorded))
                        " の工数があります。保存すると、過去の工数も新しい区分で扱われます。"
                    </p>
                }
            </div>
            form_end(
                submit: if id == 0 { "登録" } else { "保存" },
                editing: editing.clone(),
                error: error.clone()
            )
        </form>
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
