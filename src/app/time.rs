// The shard macro expands to a function that an `allow` on the item does not reach.
#![allow(clippy::too_many_arguments)]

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
use crate::features::current_user::current_user;
use crate::features::member::Member;
use crate::features::project::Project;
use crate::features::time_entry::{LIST_LIMIT, TimeEntry, format_minutes, today};

#[page(with(Metadata::new().title("工数入力 | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let user = current_user(cx)?;
    let user_id = user.id;
    let can_enter_for_others = user.can_enter_for_others;
    let members = Member::list(cx).await?;
    let projects = Project::list(cx).await?;

    // The entry being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let member = signal(cx, || user_id.to_string());
    let work_date = signal(cx, || today().to_string());
    let project = signal(cx, String::new);
    let time = signal(cx, String::new);
    let note = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Increased after every change, so the list renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        page_shell(
            title: "工数入力",
            if projects.is_empty() {
                <p class="mt-4">
                    "先に「プロダクト」と「プロジェクト」を登録してください。"
                </p>
            }
            <form
                id="entry-form"
                class="mt-8 grid gap-6 sm:grid-cols-2"
                @submit=$(async |e: Event| {
                    e.prevent_default();
                    let problem = save_entry(
                        editing.get(),
                        member.get(),
                        work_date.get(),
                        project.get(),
                        time.get(),
                        note.get(),
                    ).await;
                    if problem.is_some() {
                        error.set(problem.unwrap());
                    } else {
                        // Keep the member, date, and project, which often repeat.
                        error.set("".to_owned());
                        editing.set(0u64);
                        time.set("".to_owned());
                        note.set("".to_owned());
                        revision.increment();
                    }
                })
            >
                if can_enter_for_others {
                    field(
                        id: "member",
                        label: "対象者",
                        required: true,
                        attrs: attributes! { class="sm:col-span-2" },
                        select(
                            attrs: attributes! {
                                id="member"
                                name="member"
                                required=""
                                :value=$(member.get())
                                @change=$(|e: Event| {
                                    member.set(e.target.value);
                                    // An entry stays with its member, so stop editing it.
                                    if editing.get() != 0u64 {
                                        editing.set(0u64);
                                        time.set("".to_owned());
                                        note.set("".to_owned());
                                    }
                                    error.set("".to_owned());
                                })
                            },
                            for item in &members {
                                <option value=(item.id.to_string())>(&item.name)</option>
                            }
                        )
                    )
                }
                field(
                    id: "work-date",
                    label: "作業日",
                    required: true,
                    input(
                        attrs: attributes! {
                            id="work-date"
                            type="date"
                            name="work_date"
                            required=""
                            :value=$(work_date.get())
                            @input=$(|e: Event| work_date.set(e.target.value))
                        }
                    )
                )
                field(
                    id: "project",
                    label: "プロジェクト",
                    required: true,
                    select(
                        attrs: attributes! {
                            id="project"
                            name="project"
                            required=""
                            :value=$(project.get())
                            @change=$(|e: Event| project.set(e.target.value))
                        },
                        <option value="">"選択してください"</option>
                        for item in &projects {
                            <option value=(item.id.to_string())>
                                (&item.product.get().name)
                                " / "
                                (&item.name)
                            </option>
                        }
                    )
                )
                field(
                    id: "time",
                    label: "時間",
                    required: true,
                    support: Some("1:30 または 1.5 のように入力します。"),
                    input(
                        attrs: attributes! {
                            id="time"
                            type="text"
                            name="time"
                            required=""
                            autocomplete="off"
                            aria-describedby="time-support"
                            :value=$(time.get())
                            @input=$(|e: Event| time.set(e.target.value))
                        }
                    )
                )
                field(
                    id: "note",
                    label: "メモ",
                    required: false,
                    input(
                        attrs: attributes! {
                            id="note"
                            type="text"
                            name="note"
                            :value=$(note.get())
                            @input=$(|e: Event| note.set(e.target.value))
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
                            "記録"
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
                                time.set("".to_owned());
                                note.set("".to_owned());
                                error.set("".to_owned());
                            })
                        },
                        "修正をやめる"
                    )
                </div>
            </form>
            entry_list(
                revision: revision,
                editing: editing.clone(),
                member: member.clone(),
                work_date: work_date.clone(),
                project: project.clone(),
                time: time.clone(),
                note: note.clone(),
                error: error.clone()
            )
        )
    })
}

/// The selected member's entries, rendered on the server again whenever `member` or
/// `revision` changes. The other signals are the form's, which an entry's edit button
/// fills in.
#[shard]
pub async fn entry_list(
    cx: &Cx,
    revision: Signal<u32>,
    editing: Signal<u64>,
    member: Signal<String>,
    work_date: Signal<String>,
    project: Signal<String>,
    time: Signal<String>,
    note: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    // Reading the revision on the server makes the list depend on it.
    let _ = revision.get();
    let member_id = member.get().parse::<u64>().ok();
    // The signal comes from the browser, so check it here too.
    let user = current_user(cx)?;
    let member_id = member_id.filter(|id| user.can_enter_for(*id));
    let entries = match member_id {
        Some(id) => TimeEntry::recent(cx, id).await?,
        None => Vec::new(),
    };

    Ok(view! {
        <h2 class="mt-12">"記録した工数"</h2>
        if member_id.is_none() {
            <p class="mt-4">
                "操作中のユーザーを選ぶと、工数を入力できます。"
            </p>
        } else if entries.is_empty() {
            <p class="mt-4">"まだ記録がありません。"</p>
        } else {
            if entries.len() == LIST_LIMIT {
                <p class="mt-2 text-muted-foreground">
                    "新しい順に"
                    (LIST_LIMIT)
                    "件まで表示します。"
                </p>
            }
            table(
                attrs: attributes! { class="mt-4" },
                <thead>
                    <tr>
                        <th scope="col">"作業日"</th>
                        <th scope="col">"プロダクト"</th>
                        <th scope="col">"プロジェクト"</th>
                        <th scope="col" class="text-right">"時間"</th>
                        <th scope="col">"メモ"</th>
                        <th scope="col"><span class="sr-only">"操作"</span></th>
                    </tr>
                </thead>
                <tbody>
                    for entry in entries {
                        // Browser code can only capture plain values.
                        let id = entry.id;
                        let entry_date = entry.work_date.to_string();
                        let entry_project = entry.project_id.to_string();
                        let entry_time = format_minutes(entry.minutes);
                        let entry_note = entry.note.clone();
                        <tr id=(format!("entry-{id}"))>
                            <td class="whitespace-nowrap">(&entry_date)</td>
                            <td>(&entry.project.get().product.get().name)</td>
                            <td>(&entry.project.get().name)</td>
                            <td class="text-right tabular-nums">(&entry_time)</td>
                            <td>
                                (&entry_note)
                                if entry.entered_by_id != entry.member_id {
                                    <span class="block text-dns-14N-130 text-muted-foreground">
                                        "代理入力: "
                                        (&entry.entered_by.get().name)
                                    </span>
                                }
                            </td>
                            <td class="text-right whitespace-nowrap">
                                button(
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(|_e: Event| {
                                            editing.set(id);
                                            work_date.set(entry_date);
                                            project.set(entry_project);
                                            time.set(entry_time);
                                            note.set(entry_note);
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
                                            let problem = remove_entry(id).await;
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
        }
    })
}

/// Adds an entry for a member, or updates the one with the given id if it is not 0.
/// Returns a message for the user if the input cannot be saved.
#[procedure]
pub async fn save_entry(
    cx: &Cx,
    id: u64,
    member: String,
    work_date: String,
    project: String,
    time: String,
    note: String,
) -> Result<Option<String>> {
    let user = current_user(cx)?;
    let id = (id != 0).then_some(id);
    Ok(
        TimeEntry::save(cx, user, id, &member, &work_date, &project, &time, &note)
            .await?
            .err(),
    )
}

/// Removes an entry. Returns a message for the user if it cannot be removed.
#[procedure]
pub async fn remove_entry(cx: &Cx, id: u64) -> Result<Option<String>> {
    let user = current_user(cx)?;
    Ok(TimeEntry::remove(cx, user, id).await?.err())
}
