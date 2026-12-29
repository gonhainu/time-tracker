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
use crate::features::project::{Project, parse_hourly_rate};
use crate::features::time_entry::format_minutes;

/// The rate shown first. A placeholder for the prototype, not a measured cost.
const DEFAULT_HOURLY_RATE_YEN: &str = "5000";

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    // The project being edited, or 0 for a new one. Ids start at 1.
    let editing = signal(cx, || 0u64);
    let name = signal(cx, String::new);
    let effect = signal(cx, String::new);
    let error = signal(cx, String::new);
    // Not saved: it is there to try out different rates.
    let rate = signal(cx, || DEFAULT_HOURLY_RATE_YEN.to_owned());
    // Increased after every change, so the table renders again.
    let revision = signal(cx, || 0u32);

    Ok(view! {
        <main class="mx-auto max-w-4xl px-4 py-10">
            site_nav()
            <h1 class="text-3xl font-semibold tracking-tight">
                "プロジェクトとROI"
            </h1>
            <form
                class="mt-6 grid gap-4 sm:grid-cols-2"
                @submit=$(async |e: Event| {
                    e.prevent_default();
                    let problem = save_project(editing.get(), name.get(), effect.get()).await;
                    if problem.is_some() {
                        error.set(problem.unwrap());
                    } else {
                        error.set("".to_owned());
                        editing.set(0u64);
                        name.set("".to_owned());
                        effect.set("".to_owned());
                        revision.increment();
                    }
                })
            >
                <label class="grid gap-1 text-sm">
                    "プロジェクト名"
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
                <label class="grid gap-1 text-sm">
                    "効果額(円、不明なら空欄)"
                    input(
                        attrs: attributes! {
                            type="text"
                            name="effect"
                            inputmode="numeric"
                            autocomplete="off"
                            :value=$(effect.get())
                            @input=$(|e: Event| effect.set(e.target.value))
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
                                effect.set("".to_owned());
                                error.set("".to_owned());
                            })
                        },
                        "修正をやめる"
                    )
                </div>
            </form>
            <h2 class="mt-10 text-xl font-semibold">"プロジェクト別のROI"</h2>
            <label class="mt-4 grid max-w-48 gap-1 text-sm">
                "時間単価(円、仮の値)"
                input(
                    attrs: attributes! {
                        type="text"
                        name="rate"
                        inputmode="numeric"
                        autocomplete="off"
                        :value=$(rate.get())
                        @input=$(|e: Event| rate.set(e.target.value))
                    }
                )
            </label>
            project_table(
                rate: $(rate.get()),
                revision: revision,
                editing: editing.clone(),
                name: name,
                effect: effect,
                error: error
            )
        </main>
    })
}

/// Every project's time, cost, and ROI, rendered on the server again whenever `rate` or
/// `revision` changes. The other signals are the form's.
#[shard]
pub async fn project_table(
    cx: &Cx,
    rate: String,
    revision: Signal<u32>,
    editing: Signal<u64>,
    name: Signal<String>,
    effect: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    // Reading the revision on the server makes the table depend on it.
    let _ = revision.get();
    let rate = parse_hourly_rate(&rate);
    let projects = Project::summaries(cx).await?;

    Ok(view! {
        if rate.is_none() {
            <p class="mt-2 text-sm text-destructive" role="alert">
                "時間単価は1以上100万以下の整数で入力してください。"
            </p>
        }
        if projects.is_empty() {
            <p class="mt-4">"まだプロジェクトがありません。"</p>
        } else {
            <table class="mt-4 w-full text-left text-sm">
                <thead>
                    <tr class="border-b border-border">
                        <th class="py-2 pr-3 font-medium">"プロジェクト"</th>
                        <th class="py-2 pr-3 text-right font-medium">"工数"</th>
                        <th class="py-2 pr-3 text-right font-medium">"費用"</th>
                        <th class="py-2 pr-3 text-right font-medium">"効果額"</th>
                        <th class="py-2 pr-3 text-right font-medium">"ROI"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    for project in projects {
                        // Browser code can only capture plain values.
                        let id = project.id;
                        let project_name = project.name.clone();
                        let project_effect = project
                            .effect_yen
                            .map(|yen| yen.to_string())
                            .unwrap_or_default();
                        let cost = rate.map(|rate| project.cost_yen(rate));
                        let roi = rate.and_then(|rate| project.roi_percent(rate));
                        <tr id=(format!("project-{id}")) class="border-b border-border">
                            <td class="py-2 pr-3">(&project_name)</td>
                            <td class="py-2 pr-3 text-right tabular-nums">
                                (format_minutes(project.minutes))
                            </td>
                            <td class="py-2 pr-3 text-right tabular-nums">
                                (cost.map_or("—".to_owned(), format_yen))
                            </td>
                            <td class="py-2 pr-3 text-right tabular-nums">
                                (project.effect_yen.map_or("—".to_owned(), format_yen))
                            </td>
                            <td class="py-2 pr-3 text-right tabular-nums">
                                (roi.map_or("—".to_owned(), |roi| format!("{roi:.1}%")))
                            </td>
                            <td class="py-2 text-right whitespace-nowrap">
                                button(
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    attrs: attributes! {
                                        type="button"
                                        @click=$(|_e: Event| {
                                            editing.set(id);
                                            name.set(project_name);
                                            effect.set(project_effect);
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
            </table>
            <p class="mt-3 text-sm text-muted-foreground">
                "ROI = (効果額 − 費用) ÷ 費用。費用は工数 × 時間単価で、工数以外の費用は含みません。"
            </p>
        }
    })
}

/// Formats an amount with thousands separators, such as `1,200,000円`.
fn format_yen(yen: i64) -> String {
    let digits = yen.unsigned_abs().to_string();
    let mut text = String::new();
    if yen < 0 {
        text.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text.push('円');
    text
}

/// Adds a project, or updates the one with the given id if it is not 0.
/// Returns a message for the user if the input cannot be saved.
#[procedure]
pub async fn save_project(
    cx: &Cx,
    id: u64,
    name: String,
    effect: String,
) -> Result<Option<String>> {
    let id = (id != 0).then_some(id);
    Ok(Project::save(cx, id, &name, &effect).await?.err())
}

/// Removes a project that has no recorded time. Returns a message for the user if it
/// has some.
#[procedure]
pub async fn remove_project(cx: &Cx, id: u64) -> Result<Option<String>> {
    Ok(Project::remove(cx, id).await?.err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yen_amounts_have_thousands_separators() {
        assert_eq!(format_yen(0), "0円");
        assert_eq!(format_yen(999), "999円");
        assert_eq!(format_yen(1_200_000), "1,200,000円");
    }
}
