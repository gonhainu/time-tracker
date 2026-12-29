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
use crate::features::member::Member;

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    // The member being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let name = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Increased after every change, so the table renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        <main class="mx-auto max-w-3xl px-4 py-10">
            site_nav()
            <h1 class="text-3xl font-semibold tracking-tight">"メンバー"</h1>
            <form
                class="mt-6 grid gap-4"
                @submit=$(async |e: Event| {
                    e.prevent_default();
                    let problem = save_member(editing.get(), name.get()).await;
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
                    "名前"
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
            member_table(
                revision: revision,
                editing: editing.clone(),
                name: name,
                error: error
            )
        </main>
    })
}

/// Every member, rendered on the server again whenever `revision` changes. The other
/// signals are the form's.
#[shard]
pub async fn member_table(
    cx: &Cx,
    revision: Signal<u32>,
    editing: Signal<u64>,
    name: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    // Reading the revision on the server makes the table depend on it.
    let _ = revision.get();
    let members = Member::list(cx).await?;

    Ok(view! {
        if members.is_empty() {
            <p class="mt-8">"まだメンバーがいません。"</p>
        } else {
            <table class="mt-8 w-full text-left text-sm">
                <thead>
                    <tr class="border-b border-border">
                        <th class="py-2 pr-3 font-medium">"メンバー"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    for member in members {
                        // Browser code can only capture plain values.
                        let id = member.id;
                        let member_name = member.name.clone();
                        <tr id=(format!("member-{id}")) class="border-b border-border">
                            <td class="py-2 pr-3">(&member_name)</td>
                            <td class="py-2 text-right whitespace-nowrap">
                                button(
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(|_e: Event| {
                                            editing.set(id);
                                            name.set(member_name);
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
                                            let problem = remove_member(id).await;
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

/// Adds a member, or renames the one with the given id if it is not 0. Returns a
/// message for the user if the input cannot be saved.
#[procedure]
pub async fn save_member(cx: &Cx, id: u64, name: String) -> Result<Option<String>> {
    let id = (id != 0).then_some(id);
    Ok(Member::save(cx, id, &name).await?.err())
}

/// Removes a member who has no recorded time. Returns a message for the user if they have
/// some.
#[procedure]
pub async fn remove_member(cx: &Cx, id: u64) -> Result<Option<String>> {
    Ok(Member::remove(cx, id).await?.err())
}
