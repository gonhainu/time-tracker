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
use crate::features::current_user::current_user;
use crate::features::member::Member;

#[page(with(Metadata::new().title("メンバー | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    // Increased after every change, so the list renders again.
    let revision = signal(cx, || 0u32);
    // What the dialog asks about, and why it cannot be deleted.
    let target = signal(cx, || 0u64);
    let target_name = signal(cx, String::new);
    let refusal = signal(cx, String::new);
    let own_id = current_user(cx)?.id;

    Ok(view! {
        page_shell(
            title: "メンバー",
            list_failure()
            member_list(
                revision: revision.clone(),
                target: target.clone(),
                target_name: target_name.clone(),
                refusal: refusal.clone()
            )
            delete_dialog(
                title: "このメンバーを削除しますか",
                name: target_name,
                refusal: refusal.clone(),
                button(
                    variant: ButtonVariant::Destructive,
                    attrs: attributes! {
                        type="button"
                        :hidden=$(!refusal.get().is_empty())
                        @click=$(async |_e: Event| {
                            let problem = remove_member(target.get()).await;
                            if problem.is_some() {
                                refusal.set(problem.unwrap());
                            } else {
                                if target.get() == own_id {
                                    raw!("location.reload()", ());
                                } else {
                                    revision.increment();
                                    // Last, because the code that follows raw JavaScript is taken for a call.
                                    raw!("document.querySelector('#delete').close()", ());
                                }
                            }
                        })
                    },
                    "削除する"
                )
            )
        )
    })
}

/// The button or form for a new member, and every member. Rendered on the server again whenever
/// `revision` or `editing` changes.
#[shard]
pub async fn member_list(
    cx: &Cx,
    revision: Signal<u32>,
    target: Signal<u64>,
    target_name: Signal<String>,
    refusal: Signal<String>,
) -> Result<impl View> {
    // Which form is open. See `NEW`.
    let editing = signal(cx, String::new);
    let name = signal(cx, String::new);
    let proxy = signal(cx, || false);
    let error = signal(cx, String::new);
    // Reading these on the server makes the list depend on them.
    let _ = revision.get();
    let open = editing.get();
    let members = Member::list(cx).await?;
    let own_id = current_user(cx)?.id;

    Ok(view! {
        <div class="mt-6">
            if open == NEW {
                <section
                    class="rounded-8 border border-border p-4 sm:p-6"
                    aria-labelledby="new-heading"
                >
                    <h2 id="new-heading" class="mb-4 text-std-20B-150">
                        "メンバーを登録する"
                    </h2>
                    member_form(
                        id: 0,
                        is_self: false,
                        revision: revision.clone(),
                        editing: editing.clone(),
                        name: name.clone(),
                        proxy: proxy.clone(),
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
                            proxy.set(false);
                            error.set("".to_owned());
                            editing.set("new".to_owned());
                        })
                    },
                    "登録する"
                )
            }
        </div>
        if members.is_empty() {
            <p class="mt-6">"まだメンバーの登録がありません。"</p>
        } else {
            table(
                attrs: attributes! { class="mt-6" },
                <thead>
                    <tr>
                        <th scope="col">"メンバー"</th>
                        <th scope="col">"代理入力"</th>
                        <th scope="col"><span class="sr-only">"操作"</span></th>
                    </tr>
                </thead>
                <tbody>
                    for member in members {
                        // Browser code can only capture plain values.
                        let id = member.id;
                        let key = id.to_string();
                        let member_name = member.name.clone();
                        let member_proxy = member.can_enter_for_others;
                        if open == key {
                            <tr id=(format!("member-{id}-form"))>
                                <td colspan="3" class="py-5!">
                                    member_form(
                                        id: id,
                                        is_self: id == own_id,
                                        revision: revision.clone(),
                                        editing: editing.clone(),
                                        name: name.clone(),
                                        proxy: proxy.clone(),
                                        error: error.clone()
                                    )
                                </td>
                            </tr>
                        } else {
                            let deleted_name = member.name.clone();
                            <tr id=(format!("member-{id}"))>
                                <td class="max-sm:font-bold">(&member.name)</td>
                                <td data-label="代理入力">
                                    (if member_proxy { "できる" } else { "できない" })
                                </td>
                                <td class="sm:text-right whitespace-nowrap">
                                    button(
                                        variant: ButtonVariant::Outline,
                                        size: ROW_BUTTON,
                                        attrs: attributes! {
                                            id=(format!("edit-{id}"))
                                            type="button"
                                            @click=$(|_e: Event| {
                                                name.set(member_name);
                                                proxy.set(member_proxy);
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

/// The form for a member, or for a new one if `id` is 0.
#[component]
async fn member_form(
    cx: &Cx,
    id: u64,
    is_self: bool,
    revision: Signal<u32>,
    editing: Signal<String>,
    name: Signal<String>,
    proxy: Signal<bool>,
    error: Signal<String>,
) -> Result<impl View> {
    Ok(view! {
        <form
            class="grid gap-6"
            autocomplete="off"
            @submit=$(async |e: Event| {
                e.prevent_default();
                let problem = save_member(id, name.get(), proxy.get()).await;
                if problem.is_some() {
                    error.set(problem.unwrap());
                } else {
                    if is_self {
                        // The name and the menu above the list can change too.
                        raw!("location.reload()", ());
                    } else {
                        editing.set("".to_owned());
                        revision.increment();
                    }
                }
            })
        >
            field(
                id: "name",
                label: "名前",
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
            <label class="flex w-fit items-center gap-2 py-2">
                <input
                    type="checkbox"
                    name="can_enter_for_others"
                    class="size-6 shrink-0 accent-primary focus-indicator"
                    :checked=$(proxy.get())
                    @change=$(|e: Event| proxy.set(e.target.checked))
                >
                "他の人の工数を代理で入力できる"
            </label>
            form_end(
                submit: if id == 0 { "登録" } else { "保存" },
                editing: editing.clone(),
                error: error.clone()
            )
        </form>
    })
}

/// Adds a member, or updates the one with the given id if it is not 0. Returns a
/// message for the user if the input cannot be saved.
#[procedure]
pub async fn save_member(
    cx: &Cx,
    id: u64,
    name: String,
    can_enter_for_others: bool,
) -> Result<Option<String>> {
    let id = (id != 0).then_some(id);
    Ok(Member::save(cx, id, &name, can_enter_for_others)
        .await?
        .err())
}

/// Removes a member. Returns a message for the user if recorded time refers to them.
#[procedure]
pub async fn remove_member(cx: &Cx, id: u64) -> Result<Option<String>> {
    Ok(Member::remove(cx, id).await?.err())
}
