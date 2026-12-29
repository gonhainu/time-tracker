// The shard macro expands to a function that an `allow` on the item does not reach.
#![allow(clippy::too_many_arguments)]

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
use crate::components::select::select;
use crate::features::member::Member;
use crate::features::project::Project;
use crate::features::time_entry::{LIST_LIMIT, TimeEntry, format_minutes, today};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let members = Member::list(cx).await?;
    let projects = Project::list(cx).await?;

    // The entry being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let member = signal(cx, String::new);
    let work_date = signal(cx, || today().to_string());
    let project = signal(cx, String::new);
    let time = signal(cx, String::new);
    let note = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Increased after every change, so the list renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        <main class="mx-auto max-w-3xl px-4 py-10">
            site_nav()
            <h1 class="text-3xl font-semibold tracking-tight">"工数入力"</h1>
            if projects.is_empty() {
                <p class="mt-4">
                    "先に「プロダクト」と「プロジェクト」を登録してください。"
                </p>
            }
            <form
                class="mt-6 grid gap-4 sm:grid-cols-2"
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
                <label class="grid gap-1 text-sm sm:col-span-2">
                    "記録する人"
                    select(
                        attrs: attributes! {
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
                        <option value="">"選択してください"</option>
                        for item in &members {
                            <option value=(item.id.to_string())>(&item.name)</option>
                        }
                    )
                </label>
                <label class="grid gap-1 text-sm">
                    "作業日"
                    input(
                        attrs: attributes! {
                            type="date"
                            name="work_date"
                            required=""
                            :value=$(work_date.get())
                            @input=$(|e: Event| work_date.set(e.target.value))
                        }
                    )
                </label>
                <label class="grid gap-1 text-sm">
                    "プロジェクト"
                    select(
                        attrs: attributes! {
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
                </label>
                <label class="grid gap-1 text-sm">
                    "時間"
                    input(
                        attrs: attributes! {
                            type="text"
                            name="time"
                            required=""
                            autocomplete="off"
                            placeholder="1:30 または 1.5"
                            :value=$(time.get())
                            @input=$(|e: Event| time.set(e.target.value))
                        }
                    )
                </label>
                <label class="grid gap-1 text-sm">
                    "メモ(任意)"
                    input(
                        attrs: attributes! {
                            type="text"
                            name="note"
                            :value=$(note.get())
                            @input=$(|e: Event| note.set(e.target.value))
                        }
                    )
                </label>
                <p
                    class="text-sm text-destructive sm:col-span-2"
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
                work_date: work_date,
                project: project,
                time: time.clone(),
                note: note.clone(),
                error: error.clone()
            )
        </main>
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
    let entries = match member_id {
        Some(id) => TimeEntry::recent(cx, id).await?,
        None => Vec::new(),
    };

    Ok(view! {
        <h2 class="mt-10 text-xl font-semibold">"記録した工数"</h2>
        if member_id.is_none() {
            <p class="mt-4">
                "記録する人を選ぶと、その人の工数を表示します。"
            </p>
        } else if entries.is_empty() {
            <p class="mt-4">"まだ記録がありません。"</p>
        } else {
            if entries.len() == LIST_LIMIT {
                <p class="mt-2 text-sm text-muted-foreground">
                    "新しい順に"
                    (LIST_LIMIT)
                    "件だけを表示しています。"
                </p>
            }
            <table class="mt-4 w-full text-left text-sm">
                <thead>
                    <tr class="border-b border-border">
                        <th class="py-2 pr-3 font-medium">"作業日"</th>
                        <th class="py-2 pr-3 font-medium">"プロダクト"</th>
                        <th class="py-2 pr-3 font-medium">"プロジェクト"</th>
                        <th class="py-2 pr-3 text-right font-medium">"時間"</th>
                        <th class="py-2 pr-3 font-medium">"メモ"</th>
                        <th></th>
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
                        <tr id=(format!("entry-{id}")) class="border-b border-border">
                            <td class="py-2 pr-3 whitespace-nowrap">(&entry_date)</td>
                            <td class="py-2 pr-3">
                                (&entry.project.get().product.get().name)
                            </td>
                            <td class="py-2 pr-3">(&entry.project.get().name)</td>
                            <td class="py-2 pr-3 text-right tabular-nums">
                                (&entry_time)
                            </td>
                            <td class="py-2 pr-3">(&entry_note)</td>
                            <td class="py-2 text-right whitespace-nowrap">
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
                                            remove_entry(id).await;
                                            if editing.get() == id {
                                                editing.set(0u64);
                                            }
                                            revision.increment();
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
    let id = (id != 0).then_some(id);
    Ok(
        TimeEntry::save(cx, id, &member, &work_date, &project, &time, &note)
            .await?
            .err(),
    )
}

/// Removes an entry.
#[procedure]
pub async fn remove_entry(cx: &Cx, id: u64) -> Result<()> {
    TimeEntry::remove(cx, id).await
}
