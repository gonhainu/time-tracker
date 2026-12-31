use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    metadata::Metadata,
    router::{
        StatusCode,
        error::{forbidden, see_other},
        href, page, query_params,
        response::{IntoResponse, Response},
        route,
    },
    view::{View, attributes, component, view},
};

use super::{page_shell, time};
use crate::components::button::{ButtonVariant, button};
use crate::components::field::field;
use crate::components::input::input;
use crate::components::table::table;
use crate::features::current_user::current_user;
use crate::features::export::{Period, Totals, can_export, entries_csv};
use crate::features::time_entry::{format_minutes, today};

/// Keeps downloads to the period that the page shows, and explains failed ones.
const DOWNLOAD: Asset = asset!("{mod}/download.js");

/// The form's values. A download with an unusable period returns to the page with them.
#[query_params]
struct PeriodQuery {
    from: Option<String>,
    to: Option<String>,
}

/// Returns the values in the query, or `None` if it has neither.
fn requested(cx: &Cx) -> Option<(String, String)> {
    let query = query_params::<PeriodQuery>(cx).ok()?;
    if query.from.is_none() && query.to.is_none() {
        return None;
    }
    Some((
        query.from.clone().unwrap_or_default(),
        query.to.clone().unwrap_or_default(),
    ))
}

#[page(with(Metadata::new().title("集計と出力 | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let allowed = can_export(current_user(cx)?);
    Ok(view! {
        page_shell(
            title: "集計と出力",
            if allowed {
                totals_and_downloads()
            } else {
                (StatusCode::FORBIDDEN)
                <p class="mt-6 font-bold">
                    "このページを開く権限がありません。"
                </p>
                <p class="mt-2">
                    "全員の工数を含むため、代理入力の権限を持つ人だけが開けます。\
                     権限は「メンバー」のページで確かめられます。"
                </p>
            }
        )
    })
}

#[component]
async fn totals_and_downloads(cx: &Cx) -> Result<impl View> {
    let (from, to, period) = match requested(cx) {
        Some((from, to)) => {
            let period = Period::parse(&from, &to);
            (from, to, period)
        }
        None => {
            let period = Period::this_month();
            (period.from.to_string(), period.to.to_string(), Ok(period))
        }
    };
    let (shown, error) = match period {
        Ok(period) => (Some((period, Totals::load(cx, period).await?)), None),
        Err(error) => (None, Some(error)),
    };
    let invalid = error.is_some();

    Ok(view! {
        <form
            id="period"
            method="get"
            autocomplete="off"
            class="mt-6 flex flex-wrap items-end gap-x-6 gap-y-4"
        >
            field(
                id: "from",
                label: "開始日",
                required: true,
                attrs: attributes! { class="w-52" },
                input(
                    attrs: attributes! {
                        id="from"
                        type="date"
                        name="from"
                        required=""
                        value=(from)
                        aria-invalid=(invalid.then_some("true"))
                        aria-describedby=(invalid.then_some("period-error"))
                    }
                )
            )
            field(
                id: "to",
                label: "終了日",
                required: true,
                attrs: attributes! { class="w-52" },
                input(
                    attrs: attributes! {
                        id="to"
                        type="date"
                        name="to"
                        required=""
                        value=(to)
                        aria-invalid=(invalid.then_some("true"))
                        aria-describedby=(invalid.then_some("period-error"))
                    }
                )
            )
            button(
                variant: ButtonVariant::Outline,
                attrs: attributes! { type="submit" },
                "表示"
            )
        </form>
        if let Some(error) = error {
            <p id="period-error" class="error-text mt-4" role="alert">(error)</p>
        }
        if let Some((period, totals)) = shown {
            member_totals(period: period, totals: totals)
        }
        <script type="module" src=(DOWNLOAD)></script>
    })
}

#[component]
async fn member_totals(cx: &Cx, period: Period, totals: Totals) -> Result<impl View> {
    let Period { from, to } = period;
    let without_time = totals.without_time();
    // The day to open for a member: today if it is in the period.
    let day = Some(today())
        .filter(|day| (from..=to).contains(day))
        .unwrap_or(from);
    Ok(view! {
        <section
            class="mt-8 rounded-8 border border-border p-4 sm:p-6"
            aria-labelledby="checks-heading"
        >
            <h2 id="checks-heading" class="text-std-20B-150">
                "渡す前に確かめる点"
            </h2>
            <ul class="mt-2 list-disc pl-6">
                <li>
                    "記録が0分の人: "
                    <strong>
                        (if without_time == 0 {
                            "ない".to_owned()
                        } else {
                            format!("{without_time}人")
                        })
                    </strong>
                </li>
                <li>
                    "資産計上が未判定の工数: "
                    <strong>
                        (if totals.undecided == 0 {
                            "ない".to_owned()
                        } else {
                            format_minutes(totals.undecided)
                        })
                    </strong>
                </li>
            </ul>
        </section>

        <h2 class="mt-10">
            (from.to_string())
            " から "
            (to.to_string())
            " までの合計"
        </h2>
        table(
            attrs: attributes! { class="mt-4 max-w-2xl" },
            <thead>
                <tr>
                    <th scope="col">"メンバー"</th>
                    <th scope="col" class="text-right">"工数"</th>
                </tr>
            </thead>
            <tbody>
                for member in &totals.members {
                    <tr>
                        <td>
                            <a
                                class="text-primary underline underline-offset-[0.1875rem] \
                                    focus-indicator hover:text-primary-hover \
                                    hover:decoration-[0.1875rem]"
                                href=(time::url(cx, Some(day), Some(member.id)))
                            >
                                (&member.name)
                            </a>
                        </td>
                        <td class="text-right tabular-nums" data-label="工数">
                            (format_minutes(member.minutes))
                        </td>
                    </tr>
                }
            </tbody>
            <tfoot>
                <tr class="font-bold">
                    <th scope="row">"全体の合計"</th>
                    <td class="text-right tabular-nums" data-label="工数">
                        (format_minutes(totals.total()))
                    </td>
                </tr>
            </tfoot>
        )

        <h2 class="mt-10">"CSVを出力する"</h2>
        <p class="mt-2">
            "上に表示している期間の全員の工数を出力します。時間は分の整数です。"
        </p>
        <div class="mt-4 flex flex-wrap gap-4">
            download_button(
                action: href!(entries).resolve(cx),
                name: ENTRIES_FILE,
                period: period,
                "明細のCSV"
            )
            download_button(
                action: href!(totals_file).resolve(cx),
                name: TOTALS_FILE,
                period: period,
                "人ごとの合計のCSV"
            )
        </div>
        <div role="status">
            <p id="period-changed" class="mt-4" hidden="">
                "期間を変えました。「表示」を押して表を更新すると、出力できます。"
            </p>
        </div>
        <p id="download-error" class="error-text mt-4" role="alert" hidden=""></p>
    })
}

const ENTRIES_FILE: &str = "time-entries";
const TOTALS_FILE: &str = "member-totals";

fn file_name(name: &str, Period { from, to }: Period) -> String {
    format!("{name}_{from}_{to}.csv")
}

/// A button for a file of the period that the page shows, whatever the date fields hold.
#[component]
async fn download_button(
    cx: &Cx,
    action: String,
    name: &'static str,
    period: Period,
    #[default] child: topcoat::view::Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <form
            method="get"
            action=(action)
            autocomplete="off"
            data-download=(file_name(name, period))
        >
            <input type="hidden" name="from" value=(period.from.to_string())>
            <input type="hidden" name="to" value=(period.to.to_string())>
            button(attrs: attributes! { type="submit" }, (child))
        </form>
    })
}

/// Downloads every entry in the period.
#[route(GET "./entries")]
pub async fn entries(cx: &Cx) -> Result<Response> {
    let period = authorized_period(cx)?;
    let csv = entries_csv(cx, period).await?;
    download(cx, &file_name(ENTRIES_FILE, period), csv)
}

/// Downloads each member's total in the period.
#[route(GET "./totals")]
pub async fn totals_file(cx: &Cx) -> Result<Response> {
    let period = authorized_period(cx)?;
    let csv = Totals::load(cx, period).await?.csv(period);
    download(cx, &file_name(TOTALS_FILE, period), csv)
}

/// Returns the requested period if the current user can export. An unusable period goes
/// back to the page, which explains the problem.
fn authorized_period(cx: &Cx) -> Result<Period> {
    if !can_export(current_user(cx)?) {
        return Err(forbidden().into());
    }
    let (from, to) = requested(cx).unwrap_or_default();
    Period::parse(&from, &to).map_err(|_| {
        let form = href!(page).query([("from", from), ("to", to)]);
        see_other(form.resolve(cx)).into()
    })
}

fn download(cx: &Cx, file_name: &str, csv: String) -> Result<Response> {
    let headers = [
        ("content-type", "text/csv; charset=utf-8".to_owned()),
        (
            "content-disposition",
            format!("attachment; filename=\"{file_name}\""),
        ),
        // Everyone's time should not stay in a cache.
        ("cache-control", "no-store".to_owned()),
    ];
    (headers, csv).into_response(cx)
}
