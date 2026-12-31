use std::collections::HashMap;

use topcoat::{
    Result,
    context::{Cx, try_context},
    metadata::Metadata,
    router::{
        Body, Method, Uri,
        content::Form,
        error::{SeeOther, not_found, rewrite, see_other},
        href, page, query_params, route,
    },
    view::{View, attributes, component, view},
};

use super::{auth, time};
use crate::components::button::{ButtonVariant, button};
use crate::components::field::field;
use crate::components::input::input;
use crate::features::current_user::choose;
use crate::features::entra::Entra;
use crate::features::member::Member;

#[query_params]
struct LoginQuery {
    /// Where to go once someone is picked.
    next: Option<String>,
}

/// The URL of the login page that returns to `requested` afterwards.
pub fn before(cx: &Cx, requested: &Uri) -> String {
    let next = requested.path_and_query().map_or("/", |next| next.as_str());
    let login = href!(page);
    if next == "/" {
        login.resolve(cx)
    } else {
        login.query([("next", next)]).resolve(cx)
    }
}

/// Returns `next` if it is a path in this application, because anyone can write a link to the
/// login page. Browsers read `//host` and `/\host` as another site, and ignore tabs and line
/// breaks in between.
fn inside(next: &str) -> Option<&str> {
    let mut chars = next.chars();
    let starts_inside = chars.next() == Some('/') && chars.next() != Some('/');
    let plain = !next.contains(|c: char| c == '\\' || c.is_control());
    (starts_inside && plain).then_some(next)
}

/// Why the first member could not be registered, with the name that was entered.
struct FirstMemberProblem {
    name: String,
    message: String,
}

/// Why nobody could be signed in with Microsoft Entra ID.
pub struct SignInProblem(pub String);

/// Starts the sign-in with Microsoft Entra ID, or stands in for it if that is not configured.
#[page(with(Metadata::new().title("ログイン | 工数管理")))]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let next = query_params::<LoginQuery>(cx)
        .ok()
        .and_then(|query| query.next.clone())
        .unwrap_or_default();
    let signs_in = Entra::get(cx).is_some();
    Ok(view! {
        <main class="mx-auto max-w-2xl px-4 py-16">
            if signs_in {
                sign_in(next: next)
            } else {
                picker(next: next)
            }
        </main>
    })
}

/// The way to Microsoft, which asks for the account and the password.
#[component]
async fn sign_in(cx: &Cx, next: String) -> Result<impl View> {
    let problem = try_context::<SignInProblem>(cx);
    Ok(view! {
        <h1>"工数管理にサインインする"</h1>
        <p class="mt-4">
            "会社のMicrosoftアカウントを使う。\
             初めてサインインすると、アカウントの表示名でメンバーに登録される。"
        </p>
        if let Some(SignInProblem(message)) = problem {
            <p class="error-text mt-6" role="alert">(message)</p>
        }
        <form method="post" action=(href!(auth::start)) class="mt-8">
            <input type="hidden" name="next" value=(next)>
            button(attrs: attributes! { type="submit" }, "Microsoftでサインイン")
        </form>
    })
}

/// Lets anyone pick who they are.
#[component]
async fn picker(cx: &Cx, next: String) -> Result<impl View> {
    let members = Member::list(cx).await?;
    Ok(view! {
        <h1>"操作するユーザーを選ぶ"</h1>
        <p class="mt-4">
            "パスワードは不要で、誰でも選べる。\
             これは認証ではなく、選んだ人が本人かどうかは確かめない。"
        </p>
        if members.is_empty() {
            first_member(next: next)
        } else {
            <form method="post" action=(href!(pick))>
                <input type="hidden" name="next" value=(next)>
                <ul class="mt-8 grid gap-3 sm:grid-cols-2">
                    for member in members {
                        <li>
                            button(
                                variant: ButtonVariant::Outline,
                                attrs: attributes! {
                                    class="w-full whitespace-normal wrap-anywhere"
                                    type="submit"
                                    name="member"
                                    value=(member.id.to_string())
                                },
                                (&member.name)
                            )
                        </li>
                    }
                </ul>
            </form>
        }
    })
}

/// The form for the first member, without whom nobody could open the members page.
#[component]
async fn first_member(cx: &Cx, next: String) -> Result<impl View> {
    let problem = try_context::<FirstMemberProblem>(cx);
    Ok(view! {
        <h2 class="mt-8">"最初の1人を登録する"</h2>
        <p class="mt-2">
            "まだメンバーがいない。登録した人は、他の人の工数を代理で入力できる。"
        </p>
        <form method="post" action=(href!(register)) class="mt-6 grid gap-6">
            <input type="hidden" name="next" value=(next)>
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
                        autocomplete="off"
                        value=(problem.map(|problem| problem.name.clone()))
                        if problem.is_some() {
                            aria-invalid="true"
                            aria-describedby="name-error"
                        }
                    }
                )
            )
            if let Some(problem) = problem {
                <p id="name-error" class="error-text" role="alert">
                    (&problem.message)
                </p>
            }
            <div>
                button(attrs: attributes! { type="submit" }, "登録して始める")
            </div>
        </form>
    })
}

/// Makes the picked member the current user.
#[route(POST)]
pub async fn pick(cx: &Cx, Form(form): Form<HashMap<String, String>>) -> Result<SeeOther> {
    only_without_sign_in(cx)?;
    let id = form.get("member").and_then(|id| id.parse::<u64>().ok());
    if let Some(id) = id {
        choose(cx, id);
    }
    Ok(see_other(destination(cx, next(&form))))
}

/// Registers the first member and makes them the current user.
#[route(POST "./first")]
pub async fn register(cx: &Cx, Form(form): Form<HashMap<String, String>>) -> Result<SeeOther> {
    only_without_sign_in(cx)?;
    let name = form.get("name").map(String::as_str).unwrap_or_default();
    match Member::register_first(cx, name).await? {
        Ok(member) => {
            choose(cx, member.id);
            Ok(see_other(destination(cx, next(&form))))
        }
        // Shows the page again with the message and the name. If somebody else was first, it
        // offers them instead.
        Err(message) => {
            let login = href!(page).query([("next", next(&form))]).resolve(cx);
            Err(rewrite(login, Body::empty())
                .method(Method::GET)
                .with(FirstMemberProblem {
                    name: name.to_owned(),
                    message,
                })
                .into())
        }
    }
}

/// The page to return to, as the form carried it.
fn next(form: &HashMap<String, String>) -> &str {
    form.get("next").map(String::as_str).unwrap_or_default()
}

/// Fails where people sign in, so that nobody gets around it.
fn only_without_sign_in(cx: &Cx) -> Result<()> {
    if Entra::get(cx).is_some() {
        return Err(not_found().into());
    }
    Ok(())
}

/// Where to go after someone is picked or signed in: `next`, the page they were opening, or
/// the time page.
pub fn destination(cx: &Cx, next: &str) -> String {
    inside(next).map_or_else(|| href!(time::page).resolve(cx), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_only_to_paths_inside_the_application() {
        for next in ["/projects", "/time?date=2026-12-01&member=2", "/a//b"] {
            assert_eq!(inside(next), Some(next));
        }
        for next in [
            "",
            "projects",
            "https://example.com/",
            "//example.com",
            "/\\example.com",
            "/\t/example.com",
            "/\n/example.com",
            "\\\\example.com",
            "javascript:alert(1)",
        ] {
            assert_eq!(inside(next), None, "{next:?} should be rejected");
        }
    }
}
