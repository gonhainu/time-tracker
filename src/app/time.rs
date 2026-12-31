use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    metadata::Metadata,
    router::{
        content::Json,
        error::{RouterErrorExt, see_other},
        href, page, query_params, route,
    },
    view::{Child, View, attributes, class, component, view},
};

use super::{page_shell, projects};
use crate::components::button::{ButtonSize, ButtonVariant, button, button_variants};
use crate::components::dialog::{dialog, dialog_actions};
use crate::components::field::field;
use crate::components::input::input;
use crate::components::select::select;
use crate::features::current_user::current_user;
use crate::features::member::Member;
use crate::features::month::{Month, looks_forgotten};
use crate::features::project::{Project, ProjectLabel};
use crate::features::time_entry::{
    CurrentEntry, Problem, RowInput, SeenEntry, TimeEntry, format_minutes, is_weekend, parse_day,
    today, weekday_label,
};

/// The behavior of the table: adding rows, recording each when it is left, and taking changes back.
const SHEET: Asset = asset!("{mod}/sheet.js");

#[query_params]
struct TimeQuery {
    date: Option<String>,
    member: Option<String>,
}

/// Whose time the page shows, and on which day.
#[derive(Clone, Copy)]
struct Shown<'a> {
    user: &'a Member,
    member_id: u64,
    day: Date,
}

impl Shown<'_> {
    /// The URL of another day of the same member.
    fn on(self, cx: &Cx, day: Date) -> String {
        url(
            cx,
            Some(day),
            (self.member_id != self.user.id).then_some(self.member_id),
        )
    }
}

/// The URL of this page for a day and a member, or for today and the current user.
pub fn url(cx: &Cx, day: Option<Date>, member_id: Option<u64>) -> String {
    let day = day.map(|day| ("date", day.to_string()));
    let member = member_id.map(|id| ("member", id.to_string()));
    let query: Vec<_> = day.into_iter().chain(member).collect();
    if query.is_empty() {
        href!(page).resolve(cx)
    } else {
        href!(page).query(query).resolve(cx)
    }
}

#[page(with(Metadata::new().title("工数入力 | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let user = current_user(cx)?;
    let query = query_params::<TimeQuery>(cx).ok_or_bad_request("invalid query")?;
    let members = if user.can_enter_for_others {
        Member::list(cx).await?
    } else {
        Vec::new()
    };

    // Without permission, only the user's own time is shown. The URL then loses what it
    // cannot show, so it never names somebody else than the page.
    let day = query.date.as_deref().and_then(parse_day);
    let member = query.member.as_deref().and_then(|id| {
        let id = id.parse::<u64>().ok()?;
        members.iter().find(|member| member.id == id)
    });
    if day.is_none() && query.date.is_some() || member.is_none() && query.member.is_some() {
        return Err(see_other(url(cx, day, member.map(|member| member.id))).into());
    }
    let member = member.unwrap_or(user);
    let shown = Shown {
        user,
        member_id: member.id,
        day: day.unwrap_or_else(today),
    };

    let projects: Vec<ProjectLabel> = Project::list(cx)
        .await?
        .iter()
        .map(Project::label)
        .collect();
    let month = Month::load(cx, member.id, shown.day).await?;
    let entries = TimeEntry::on_day(cx, member.id, shown.day).await?;
    let recent = TimeEntry::recent_projects(cx, member.id).await?;
    let rows = rows(&entries, recent);

    // Everything below is rendered from owned values.
    let member_id = member.id;
    let member_name = (member.id != user.id).then(|| member.name.clone());
    let options: Vec<(u64, String)> = members
        .iter()
        .map(|member| (member.id, member.name.clone()))
        .collect();
    let choices = serde_json::to_string(&projects)?;

    Ok(view! {
        page_shell(
            title: "工数入力",
            wide: true,
            if !options.is_empty() {
                <form method="get" class="mt-6">
                    <input type="hidden" name="date" value=(shown.day.to_string())>
                    field(
                        id: "member",
                        label: "対象者",
                        required: true,
                        support: Some(
                            "選ぶと、その人の工数に切り替わります。",
                        ),
                        attrs: attributes! { class="max-w-sm" },
                        select(
                            attrs: attributes! {
                                id="member"
                                name="member"
                                autocomplete="off"
                                aria-describedby="member-support"
                            },
                            for (id, name) in &options {
                                <option value=(id.to_string()) selected=(*id == member_id)>
                                    (name)
                                </option>
                            }
                        )
                    )
                </form>
            }
            calendar(shown: shown, month: month)
            <section class="mt-10" aria-labelledby="day-heading">
                <h2 id="day-heading" class="outline-none" tabindex="-1">
                    (day_label(shown.day))
                    if let Some(name) = &member_name {
                        " "
                        (name)
                        "の工数"
                    }
                </h2>
                if projects.is_empty() {
                    <p class="mt-4">
                        "まだプロジェクトがありません。工数を入力する前に登録してください。"
                    </p>
                    <p class="mt-4">
                        <a
                            class=(button_variants(
                                ButtonVariant::Primary,
                                ButtonSize::Md,
                            ))
                            href=(href!(projects::page))
                        >
                            "プロジェクトを登録する"
                        </a>
                    </p>
                } else {
                    <form
                        id="sheet"
                        class="mt-4"
                        method="post"
                        autocomplete="off"
                        novalidate=""
                        data-save=(href!(save))
                        data-delete=(href!(delete))
                        data-member=(member_id.to_string())
                        data-day=(shown.day.to_string())
                        data-projects=(choices)
                    >
                        <table
                            id="rows"
                            aria-labelledby="day-heading"
                            class="w-full border-collapse text-left max-sm:block"
                        >
                            <thead class="max-sm:hidden">
                                <tr
                                    class="border-b border-foreground bg-header *:px-3 *:py-3 \
                                        *:text-dns-16B-130"
                                >
                                    <th scope="col">"プロジェクト"</th>
                                    <th scope="col" class="w-32">"時間"</th>
                                    <th scope="col" class="w-2/5">"メモ"</th>
                                    <th scope="col" class="w-76">"操作"</th>
                                </tr>
                            </thead>
                            for row in rows {
                                sheet_row(row: row)
                            }
                        </table>
                        <p class="mt-2 text-muted-foreground">
                            "時間は 1:30 または 1.5 のように入力します。行を離れるか Enter を押すと記録します。"
                            <span class="max-sm:hidden">
                                "行の操作には、次の行の時間から Shift+Tab で移れます。"
                            </span>
                        </p>
                        <div class="mt-6 max-w-xl">
                            <label for="add-row" class="text-std-16B-170">
                                "行を追加"
                            </label>
                            <p id="add-row-support" class="mb-2 text-muted-foreground">
                                "番号か名前で検索"
                            </p>
                            project_search(
                                id: Some("add-row"),
                                support: Some("add-row-support")
                            )
                        </div>
                        <p class="mt-8 border-t border-border pt-6">
                            "この日の合計 "
                            <strong
                                id="day-total"
                                class="text-std-20B-150 tabular-nums"
                            >
                                (format_minutes(
                                    entries.iter().map(|entry| entry.minutes).sum(),
                                ))
                            </strong>
                        </p>
                        // Reads out what the rows show.
                        <p id="announcement" class="sr-only" role="status"></p>
                    </form>
                    <template id="new-row">sheet_row(row: Row::default())</template>
                    <template id="project-option">
                        <li
                            role="option"
                            class="cursor-default rounded-6 px-3 py-2 wrap-anywhere \
                                hover:bg-muted aria-selected:bg-primary-subtle-hover \
                                aria-selected:outline aria-selected:outline-foreground"
                        ></li>
                    </template>
                    dialog(
                        id: "leave",
                        title: "記録せずに移りますか",
                        <p>"記録されていない入力は失われます。"</p>
                        dialog_actions(
                            button(
                                attrs: attributes! { type="button" value="leave" },
                                "移る"
                            )
                            button(
                                variant: ButtonVariant::Outline,
                                attrs: attributes! { type="button" value="stay" },
                                "移らない"
                            )
                        )
                    )
                    // Takes the place of a deleted entry's row, until the page is left.
                    <template id="deleted-row">
                        <tbody
                            class="border-b border-border max-sm:block"
                            data-deleted=""
                        >
                            <tr class="max-sm:block">
                                <td colspan="4" class="p-3 max-sm:block max-sm:px-1">
                                    <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                                        <p class="wrap-anywhere" data-text=""></p>
                                        button(
                                            variant: ButtonVariant::Outline,
                                            size: ButtonSize::Sm,
                                            attrs: attributes! { type="button" value="undo" },
                                            "元に戻す"
                                        )
                                    </div>
                                    <p class="error-text mt-2" data-error="" hidden=""></p>
                                </td>
                            </tr>
                        </tbody>
                    </template>
                }
                <script type="module" src=(SHEET)></script>
            </section>
        )
    })
}

/// A day in a heading, such as `12月30日(水)`.
fn day_label(day: Date) -> String {
    format!("{}月{}日({})", day.month(), day.day(), weekday_label(day))
}

/// The day to select after moving to another month: today, or the first.
fn landing_day(first: Date) -> Date {
    let today = today();
    if today.first_of_month() == first {
        today
    } else {
        first
    }
}

/// The month in one row for each project, with a column for every day that leads to it.
///
/// On a narrow screen only this part scrolls sideways, and the names move to a row above the
/// times, where they stay in view.
#[component]
async fn calendar(cx: &Cx, shown: Shown<'_>, month: Month) -> Result<impl View> {
    let today = today();
    let first = shown.day.first_of_month();
    let previous = first.yesterday().ok().map(Date::first_of_month);
    let next = first.last_of_month().tomorrow().ok();
    let day_totals = month.day_totals();
    let columns = month.days.len() + 1;
    let days: Vec<Day> = month
        .days
        .iter()
        .map(|&day| Day {
            day,
            shade: if day == shown.day {
                "bg-primary-subtle"
            } else if is_weekend(day) {
                "bg-header"
            } else {
                ""
            },
        })
        .collect();

    Ok(view! {
        <section id="calendar" class="mt-8" aria-labelledby="month-heading">
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                <h2 id="month-heading">
                    (first.year())
                    "年"
                    (first.month())
                    "月"
                </h2>
                if let Some(previous) = previous {
                    step(href: shown.on(cx, landing_day(previous)), "前の月")
                }
                if let Some(next) = next {
                    step(href: shown.on(cx, landing_day(next)), "次の月")
                }
                step(href: shown.on(cx, today), "今日")
                <p class="sm:ml-auto">
                    "月の合計 "
                    <strong class="text-std-20B-150 tabular-nums">
                        (format_minutes(month.total()))
                    </strong>
                </p>
            </div>
            // `relative` keeps visually hidden text in the cells from widening the page.
            <div id="calendar-scroll" class="relative mt-3 overflow-x-auto pb-1">
                <table
                    aria-labelledby="month-heading"
                    class="w-full border-separate border-spacing-0 text-dns-14N-130 \
                        tabular-nums [&_:is(td,th)]:border-b [&_:is(td,th)]:border-border"
                >
                    <thead>
                        <tr>
                            <th scope="col" class=(class!(NAME_CELL, "bg-background"))>
                                <span class="sr-only">"プロジェクト"</span>
                            </th>
                            for Day { day, shade } in &days {
                                <th scope="col" class=(class!("p-0", *shade))>
                                    <a
                                        class="flex min-h-11 min-w-9.5 sm:min-w-8 flex-col items-center \
                                            justify-center rounded-4 no-underline \
                                            focus-indicator hover:underline \
                                            focus-visible:relative focus-visible:z-20 \
                                            aria-[current=date]:bg-primary \
                                            aria-[current=date]:text-primary-foreground"
                                        href=(shown.on(cx, *day))
                                        data-day=(day.to_string())
                                        aria-label=(format!(
                                            "{}{}",
                                            day_label(*day),
                                            if *day == today { " 今日" } else { "" },
                                        ))
                                        aria-current=((*day == shown.day).then_some("date"))
                                    >
                                        <span
                                            class=(class!(
                                                "text-dns-16B-130",
                                                "border-b-2 border-current" if *day == today,
                                            ))
                                        >
                                            (day.day())
                                        </span>
                                        <span class="font-normal">(weekday_label(*day))</span>
                                    </a>
                                </th>
                            }
                            <th
                                scope="col"
                                class=(class!(TOTAL_CELL, "text-dns-16B-130"))
                            >
                                "計"
                            </th>
                        </tr>
                    </thead>
                    <tbody>
                        <tr class="font-bold">
                            <th scope="row" class=(class!(NAME_CELL, "bg-background"))>
                                "日ごとの合計"
                            </th>
                            for (Day { day, shade }, minutes) in days
                                .iter()
                                .zip(&day_totals) {
                                <td
                                    class=(class!(TIME_CELL, *shade))
                                    data-day=(day.to_string())
                                >
                                    if *minutes > 0 {
                                        (format_minutes(*minutes))
                                    } else if looks_forgotten(*day, *minutes, today) {
                                        <span class="font-normal text-muted-foreground">
                                            "なし"
                                        </span>
                                    }
                                </td>
                            }
                            <td class=(TOTAL_CELL)>(format_minutes(month.total()))</td>
                        </tr>
                        for row in &month.projects {
                            let names = row.project.names();
                            // The name in the row below is hidden at this width, but still
                            // read out.
                            <tr class="sm:hidden" aria-hidden="true">
                                <td colspan=(columns.to_string()) class="border-b-0! p-0">
                                    <span
                                        class="sticky left-0 inline-block \
                                            max-w-[calc(100vw-2rem)] px-1 pt-2 \
                                            wrap-anywhere"
                                    >
                                        (&names)
                                    </span>
                                </td>
                            </tr>
                            <tr>
                                <th
                                    scope="row"
                                    class=(class!(NAME_CELL, "bg-background font-normal"))
                                >
                                    (&names)
                                </th>
                                for (Day { day, shade }, minutes) in days
                                    .iter()
                                    .zip(&row.minutes) {
                                    <td
                                        class=(class!(TIME_CELL, *shade))
                                        data-day=(day.to_string())
                                    >
                                        if *minutes > 0 {
                                            (format_minutes(*minutes))
                                        }
                                    </td>
                                }
                                <td class=(class!(TOTAL_CELL, "font-bold"))>
                                    (format_minutes(row.total()))
                                </td>
                            </tr>
                        }
                    </tbody>
                </table>
            </div>
        </section>
    })
}

/// A link to another month, or to today.
#[component]
async fn step(cx: &Cx, href: String, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! {
        <a class=(button_variants(ButtonVariant::Outline, ButtonSize::Sm)) href=(href)>
            (child)
        </a>
    })
}

/// A column of the calendar and the background that tells it apart.
struct Day {
    day: Date,
    shade: &'static str,
}

/// Classes for the names at the start of the calendar's rows. They stay in view, except on a
/// narrow screen, which shows them in a row of their own.
const NAME_CELL: &str = "max-sm:sr-only sm:sticky sm:left-0 sm:z-10 sm:w-56 sm:min-w-40 \
    px-2 py-2 text-left wrap-anywhere";

const TIME_CELL: &str = "cursor-pointer px-px py-2 text-center whitespace-nowrap";

const TOTAL_CELL: &str = "bg-background px-2 py-2 text-right whitespace-nowrap \
    sm:sticky sm:right-0 sm:z-10";

/// A row of the day's table. The default is an empty row whose project is still to be chosen,
/// which the browser also copies for the rows it adds.
#[derive(Default)]
struct Row {
    project: Option<ProjectLabel>,
    entry: Option<RecordedEntry>,
}

struct RecordedEntry {
    id: u64,
    minutes: i64,
    note: String,
    /// Who last saved it, if that is not the person it belongs to.
    entered_by: Option<String>,
}

/// The recorded entries, then the recent projects without one. Someone who never recorded
/// anything gets one empty row to start from.
fn rows(entries: &[TimeEntry], recent: Vec<ProjectLabel>) -> Vec<Row> {
    let mut rows: Vec<Row> = entries
        .iter()
        .map(|entry| Row {
            project: Some(entry.project.get().label()),
            entry: Some(RecordedEntry {
                id: entry.id,
                minutes: entry.minutes,
                note: entry.note.clone(),
                entered_by: (entry.entered_by_id != entry.member_id)
                    .then(|| entry.entered_by.get().name.clone()),
            }),
        })
        .collect();
    let unrecorded = recent
        .into_iter()
        .filter(|project| entries.iter().all(|entry| entry.project_id != project.id));
    rows.extend(unrecorded.map(|project| Row {
        project: Some(project),
        entry: None,
    }));
    if rows.is_empty() {
        rows.push(Row::default());
    }
    rows
}

/// The ways out of a problem with a row. The browser shows those that apply.
const RESOLUTIONS: [(&str, &str); 7] = [
    ("retry", "もう一度"),
    ("reset", "記録した値に戻す"),
    ("theirs", "相手の値を使う"),
    ("overwrite", "自分の値で上書きする"),
    ("renew", "自分の値で記録し直す"),
    ("drop", "行を消す"),
    ("delete-anyway", "それでも削除する"),
];

#[component]
async fn sheet_row(cx: &Cx, row: Row) -> Result<impl View> {
    let Row { project, entry } = row;
    let project_id = project.as_ref().map(|project| project.id.to_string());
    let label = project.map(|project| format!("{} {}", project.id, project.names()));
    let time = entry
        .as_ref()
        .map(|entry| format_minutes(entry.minutes))
        .unwrap_or_default();
    let note = entry
        .as_ref()
        .map(|entry| entry.note.clone())
        .unwrap_or_default();
    let entered_by = entry.as_ref().and_then(|entry| entry.entered_by.clone());
    let recorded = entry.is_some();
    let unchosen = project_id.is_none();
    Ok(view! {
        // Each row has a body of its own, which also holds its error message.
        <tbody
            class="border-b border-border max-sm:block max-sm:py-2"
            data-project=(project_id)
            if let Some(entry) = &entry {
                data-entry=(entry.id.to_string())
                data-minutes=(entry.minutes.to_string())
                data-note=(&entry.note)
            }
        >
            <tr
                class="align-top *:p-3 max-sm:grid max-sm:grid-cols-[7rem_1fr] \
                    max-sm:*:px-1 max-sm:*:py-1"
            >
                <th
                    scope="row"
                    class="font-normal wrap-anywhere max-sm:col-span-2 \
                        sm:not-has-[[data-choose]]:pt-5.5!"
                >
                    if let Some(label) = label {
                        <span data-label="">(label)</span>
                    } else {
                        <span data-label="" hidden=""></span>
                        <div data-choose="">
                            project_search(
                                label: Some("プロジェクトを番号か名前で検索")
                            )
                        </div>
                    }
                    <p class="error-text" data-error="project" hidden=""></p>
                </th>
                <td>
                    <label>
                        <span class="text-dns-14N-130 sm:sr-only">"時間"</span>
                        input(
                            attrs: attributes! { type="text" name="time" class="px-3" value=(time) }
                        )
                    </label>
                </td>
                <td>
                    <label>
                        <span class="text-dns-14N-130 sm:sr-only">"メモ"</span>
                        input(
                            attrs: attributes! { type="text" name="note" class="px-3" value=(note) }
                        )
                    </label>
                    // Always takes up its line, so that recording a row does not move the next one.
                    <p
                        class="mt-1 flex min-h-5 flex-wrap gap-x-3 text-dns-14N-130 \
                            text-muted-foreground"
                    >
                        <span class="empty:hidden" data-status=""></span>
                        <span data-entered-by="" hidden=(entered_by.is_none())>
                            "代理入力: "
                            <span>(entered_by.unwrap_or_default())</span>
                        </span>
                    </p>
                </td>
                <td class="max-sm:col-span-2 sm:pt-4.5!">
                    <div class="flex flex-wrap gap-2">
                        button(
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Sm,
                            attrs: attributes! {
                                type="button"
                                value="repeat"
                                title="同じプロジェクトの行を増やす"
                                hidden=(unchosen)
                            },
                            "＋行"
                        )
                        button(
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            attrs: attributes! { type="button" value="delete" hidden=(!recorded) },
                            "削除"
                        )
                        button(
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::Sm,
                            attrs: attributes! { type="button" value="remove" hidden="" },
                            "行を消す"
                        )
                        button(
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Sm,
                            attrs: attributes! { type="button" value="revert" hidden="" },
                            "元に戻す"
                        )
                    </div>
                </td>
            </tr>
            <tr hidden="" class="max-sm:block">
                <td colspan="4" class="px-3 pb-3 max-sm:block max-sm:px-1">
                    <p class="error-text" data-error="time"></p>
                    <div
                        class="mt-2 flex flex-wrap gap-2 not-has-[button:not([hidden])]:hidden"
                    >
                        for (value, label) in RESOLUTIONS {
                            button(
                                variant: ButtonVariant::Outline,
                                size: ButtonSize::Sm,
                                attrs: attributes! { type="button" value=(value) hidden="" },
                                (label)
                            )
                        }
                    </div>
                </td>
            </tr>
        </tbody>
    })
}

/// A text field that finds a project by its number or a part of its names. The browser fills in
/// the list of matches.
#[component]
async fn project_search(
    cx: &Cx,
    #[default] id: Option<&'static str>,
    #[default] support: Option<&'static str>,
    #[default] label: Option<&'static str>,
) -> Result<impl View> {
    Ok(view! {
        <div class="relative" data-search="">
            input(
                attrs: attributes! {
                    id=(id)
                    type="text"
                    role="combobox"
                    aria-autocomplete="list"
                    aria-expanded="false"
                    aria-describedby=(support)
                    aria-label=(label)
                    enterkeyhint="done"
                }
            )
            <ul
                role="listbox"
                aria-label="プロジェクトの候補"
                class="absolute inset-x-0 top-full z-30 mt-1 max-h-80 overflow-y-auto \
                    rounded-8 border border-border bg-popover p-1 font-normal \
                    text-popover-foreground shadow-1"
                hidden=""
            ></ul>
            <p role="status" class="text-muted-foreground"></p>
        </div>
    })
}

/// A row of a member's day to record.
#[derive(Deserialize)]
pub struct SaveRequest {
    member: u64,
    day: String,
    row: RowInput,
}

/// What the browser is told about a request. Nothing was changed if there is a problem.
#[derive(Default, Serialize)]
pub struct Outcome {
    problem: Option<Problem>,
    /// The entry as it was recorded.
    entry: Option<CurrentEntry>,
}

/// Records one row.
#[route(POST "./save")]
pub async fn save(cx: &Cx, Json(request): Json<SaveRequest>) -> Result<Json<Outcome>> {
    let SaveRequest { member, day, row } = request;
    let user = current_user(cx)?;
    let outcome = match TimeEntry::record(cx, user, member, &day, &row).await? {
        Ok(entry) => Outcome {
            entry: Some(entry),
            ..Outcome::default()
        },
        Err(problem) => Outcome {
            problem: Some(problem),
            ..Outcome::default()
        },
    };
    Ok(Json(outcome))
}

/// The entry to delete, as the browser last saw it.
#[derive(Deserialize)]
pub struct DeleteRequest {
    member: u64,
    day: String,
    entry: SeenEntry,
}

/// Deletes an entry.
#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Json(request): Json<DeleteRequest>) -> Result<Json<Outcome>> {
    let DeleteRequest { member, day, entry } = request;
    let user = current_user(cx)?;
    let outcome = match TimeEntry::remove(cx, user, member, &day, &entry).await? {
        Ok(()) => Outcome::default(),
        Err(problem) => Outcome {
            problem: Some(problem),
            ..Outcome::default()
        },
    };
    Ok(Json(outcome))
}
