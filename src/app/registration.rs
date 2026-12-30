//! What the pages for products, projects, and members share. Each lists what is registered,
//! opens a form above the list or in the place of a row, and asks before deleting.

use topcoat::{
    Result,
    asset::{Asset, asset},
    context::Cx,
    runtime::{Event, Signal},
    view::{Child, View, attributes, component, view},
};

use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::dialog::{dialog, dialog_actions};

const SCRIPT: Asset = asset!("{mod}/registration.js");

/// What [`Signal`] `editing` holds while the form for a new item is open. It holds an id while
/// that item's form is open, and nothing while there is no form.
pub const NEW: &str = "new";

/// The messages and buttons at the end of a form. `error` says why the input cannot be saved.
#[component]
pub async fn form_end(
    cx: &Cx,
    submit: &'static str,
    editing: Signal<String>,
    error: Signal<String>,
) -> Result<impl View> {
    Ok(view! {
        <p
            id="form-error"
            class="error-text"
            role="alert"
            :hidden=$(error.get().is_empty())
        >
            $(error.get())
        </p>
        failure(
            message: "保存できませんでした。入力した値は残っています。時間をおいて、もう一度押してください。"
        )
        <div class="flex flex-wrap gap-3">
            button(attrs: attributes! { type="submit" }, (submit))
            button(
                variant: ButtonVariant::Outline,
                attrs: attributes! {
                    type="button"
                    @click=$(|_e: Event| editing.set("".to_owned()))
                },
                "やめる"
            )
        </div>
    })
}

/// A message that the script shows when a request fails.
#[component]
async fn failure(cx: &Cx, message: &'static str) -> Result<impl View> {
    Ok(view! {
        <div role="alert" class="contents">
            <p class="error-text" data-failure="" hidden="">(message)</p>
        </div>
    })
}

/// A message above a list that the script shows when the list cannot be rendered again.
#[component]
pub async fn list_failure(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div role="alert">
            <p id="list-failure" class="error-text mt-6" hidden="">
                "一覧を更新できませんでした。時間をおいて、ページを再読み込みしてください。"
            </p>
        </div>
    })
}

/// The dialog that asks before deleting `name`. `refusal` says why it cannot be deleted. Pass
/// the button that deletes as the child.
#[component]
pub async fn delete_dialog(
    cx: &Cx,
    title: &'static str,
    name: Signal<String>,
    refusal: Signal<String>,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        dialog(
            id: "delete",
            title: title,
            <p class="font-bold">$(name.get())</p>
            <p>"削除すると元に戻せません。"</p>
            <p class="error-text" role="alert" :hidden=$(refusal.get().is_empty())>
                $(refusal.get())
            </p>
            failure(
                message: "削除できませんでした。時間をおいて、もう一度押してください。"
            )
            dialog_actions(
                (child)
                button(
                    variant: ButtonVariant::Outline,
                    attrs: attributes! { type="button" data-dialog="close" },
                    $(if refusal.get().is_empty() { "やめる" } else { "閉じる" })
                )
            )
        )
        <script type="module" src=(SCRIPT)></script>
    })
}

/// The size of the buttons in a row.
pub const ROW_BUTTON: ButtonSize = ButtonSize::Sm;
