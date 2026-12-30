use topcoat::{
    Result,
    context::Cx,
    view::{Child, StaticClass, View, class, component, view},
};

/// Classes for the dialog, which sits in the middle of the screen over a dimmed page.
const DIALOG: StaticClass = class!(
    "m-auto w-full max-w-[min(32rem,calc(100vw-2rem))] rounded-8 border border-foreground",
    "bg-background p-4 text-foreground shadow-3 sm:p-6",
    "backdrop:bg-opacity-gray-600 forced-colors:backdrop:bg-[#000b]",
);

/// A question that has to be answered before going on, in a native modal `<dialog>`.
///
/// Pass the text and the buttons as children, the buttons in [`dialog_actions`]. Open it with
/// `showModal()`. The Escape key closes it, so closing must be the harmless answer.
///
/// ```ignore
/// view! {
///     dialog(
///         id: "delete",
///         title: "Delete this?",
///         <p>"This cannot be undone."</p>
///         dialog_actions(button("Delete") button("Cancel"))
///     )
/// }
/// ```
#[component]
pub async fn dialog(
    cx: &Cx,
    id: &'static str,
    title: &'static str,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let title_id = format!("{id}-title");
    Ok(view! {
        <dialog id=(id) class=(DIALOG) aria-labelledby=(&title_id)>
            <h2 id=(&title_id) class="outline-none" tabindex="-1" autofocus="">
                (title)
            </h2>
            <div class="mt-4 grid gap-4 wrap-anywhere">(child)</div>
        </dialog>
    })
}

/// The buttons at the end of a [`dialog`].
#[component]
pub async fn dialog_actions(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! { <div class="mt-4 flex flex-wrap gap-3">(child)</div> })
}
