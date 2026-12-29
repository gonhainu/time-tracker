use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, View, class, component, view},
};

/// A form control with its label, whether it is required, and support text.
///
/// Pass the control as the child and give it the same `id`. `support` explains the
/// expected input. When it is set, point the control's `aria-describedby` at the id
/// followed by `-support`. Set the control's own `required` attribute too: it is what
/// announces the requirement to screen readers, so the visible mark stays out of the label.
///
/// ```ignore
/// view! {
///     field(
///         id: "time",
///         label: "Time",
///         required: true,
///         support: Some("For example, 1:30"),
///         input(
///             attrs: attributes! {
///                 id="time"
///                 required=""
///                 aria-describedby="time-support"
///             }
///         )
///     )
/// }
/// ```
#[component]
pub async fn field(
    cx: &Cx,
    id: &'static str,
    label: &'static str,
    required: bool,
    #[default] support: Option<&'static str>,
    #[default] mut attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <div
            class=(class!("flex min-w-0 flex-col gap-2", attrs.remove("class")))
            (attrs)
        >
            <div class="flex flex-wrap items-baseline gap-x-2">
                <label for=(id) class="text-std-16B-170">(label)</label>
                if required {
                    <span class="text-destructive" aria-hidden="true">"※必須"</span>
                } else {
                    <span class="text-muted-foreground" aria-hidden="true">
                        "※任意"
                    </span>
                }
            </div>
            if let Some(support) = support {
                <p id=(format!("{id}-support")) class="text-muted-foreground">
                    (support)
                </p>
            }
            // Lines up controls in the same row when only one has support text.
            <div class="mt-auto">(child)</div>
        </div>
    })
}
