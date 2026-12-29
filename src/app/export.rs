use topcoat::{
    Result,
    context::Cx,
    router::{
        error::{forbidden, see_other},
        href, page, query_params,
        response::{IntoResponse, Response},
        route,
    },
    view::{View, attributes, view},
};

use super::site_nav;
use crate::components::button::{ButtonVariant, button};
use crate::components::field::field;
use crate::components::input::input;
use crate::features::current_user::current_user;
use crate::features::export::{Period, can_export, entries_csv, member_totals_csv};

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

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let user = current_user(cx).await?;
    let (from, to, error) = match requested(cx) {
        Some((from, to)) => {
            let error = Period::parse(&from, &to).err();
            (from, to, error)
        }
        None => {
            let period = Period::this_month();
            (period.from.to_string(), period.to.to_string(), None)
        }
    };

    Ok(view! {
        <main class="mx-auto max-w-5xl px-4 pt-4 pb-16">
            site_nav()
            <h1>"CSV出力"</h1>
            if user.is_none() {
                <p class="mt-4">
                    "「工数入力」で操作中のユーザーを選ぶと、出力できます。"
                </p>
            } else if !user.as_ref().is_some_and(can_export) {
                <p class="mt-4">
                    "CSVを出力する権限がありません。"
                </p>
                <p>
                    "全員の工数を含むため、他の人の工数を入力できる人だけが出力できます。"
                </p>
            } else {
                <p class="mt-4">
                    "全員の工数を出力します。開始日と終了日の工数も含みます。"
                </p>
                <form method="get" class="mt-8 grid gap-6 sm:grid-cols-2">
                    field(
                        id: "from",
                        label: "開始日",
                        required: true,
                        input(
                            attrs: attributes! {
                                id="from"
                                type="date"
                                name="from"
                                required=""
                                value=(&from)
                                aria-invalid=(error.is_some().then_some("true"))
                                aria-describedby=(error.is_some().then_some("period-error"))
                            }
                        )
                    )
                    field(
                        id: "to",
                        label: "終了日",
                        required: true,
                        input(
                            attrs: attributes! {
                                id="to"
                                type="date"
                                name="to"
                                required=""
                                value=(&to)
                                aria-invalid=(error.is_some().then_some("true"))
                                aria-describedby=(error.is_some().then_some("period-error"))
                            }
                        )
                    )
                    if let Some(error) = &error {
                        <p
                            id="period-error"
                            class="error-text sm:col-span-2"
                            role="alert"
                        >
                            (error)
                        </p>
                    }
                    <div class="flex flex-col items-start gap-2">
                        button(
                            attrs: attributes! {
                                type="submit"
                                formaction=(href!(entries))
                                aria-describedby="entries-support"
                            },
                            "明細を出力"
                        )
                        <p id="entries-support" class="text-muted-foreground">
                            "1件の記録を1行にします。"
                        </p>
                    </div>
                    <div class="flex flex-col items-start gap-2">
                        button(
                            variant: ButtonVariant::Outline,
                            attrs: attributes! {
                                type="submit"
                                formaction=(href!(totals))
                                aria-describedby="totals-support"
                            },
                            "人ごとの合計を出力"
                        )
                        <p id="totals-support" class="text-muted-foreground">
                            "期間の合計を1人1行にします。記録のない人は0分です。"
                        </p>
                    </div>
                </form>
            }
        </main>
    })
}

/// Downloads every entry in the period.
#[route(GET "/export/entries")]
pub async fn entries(cx: &Cx) -> Result<Response> {
    let period = authorized_period(cx).await?;
    let csv = entries_csv(cx, period).await?;
    download(cx, "time-entries", period, csv)
}

/// Downloads each member's total in the period.
#[route(GET "/export/totals")]
pub async fn totals(cx: &Cx) -> Result<Response> {
    let period = authorized_period(cx).await?;
    let csv = member_totals_csv(cx, period).await?;
    download(cx, "member-totals", period, csv)
}

/// Returns the requested period if the current user can export. An unusable period goes
/// back to the page, which explains the problem.
async fn authorized_period(cx: &Cx) -> Result<Period> {
    if !current_user(cx).await?.as_ref().is_some_and(can_export) {
        return Err(forbidden().into());
    }
    let (from, to) = requested(cx).unwrap_or_default();
    Period::parse(&from, &to).map_err(|_| {
        let form = href!(page).query([("from", from), ("to", to)]);
        see_other(form.resolve(cx)).into()
    })
}

fn download(cx: &Cx, name: &str, Period { from, to }: Period, csv: String) -> Result<Response> {
    let headers = [
        ("content-type", "text/csv; charset=utf-8".to_owned()),
        (
            "content-disposition",
            format!("attachment; filename=\"{name}_{from}_{to}.csv\""),
        ),
        // Everyone's time should not stay in a cache.
        ("cache-control", "no-store".to_owned()),
    ];
    (headers, csv).into_response(cx)
}
