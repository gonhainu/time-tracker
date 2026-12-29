use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, StaticClass, View, class, component, view},
};

/// Classes for the input's dimensions, border, and interaction states.
const INPUT: StaticClass = class!(
    "h-12 w-full min-w-0 rounded-lg border border-input bg-background px-4",
    "text-base transition-[color,background-color,border-color] focus-indicator",
    "hover:border-foreground",
    "placeholder:text-muted-foreground",
    "file:mr-3 file:h-full file:border-0 file:bg-transparent file:text-base file:font-bold",
    "aria-invalid:border-destructive aria-invalid:hover:border-destructive-hover",
    "disabled:pointer-events-none disabled:border-disabled disabled:bg-muted",
);

/// A styled input.
///
/// Pass input attributes and event handlers through `attrs`. Extra classes are added to
/// the input's classes. It fills its container by default. Set `aria-invalid="true"` to
/// show the error border.
///
/// Do not explain the expected input in a placeholder, which disappears while typing. Pass
/// it as the support text of a [`field`](super::field::field) instead.
///
/// ```ignore
/// view! {
///     input(attrs: attributes! { type="email" name="email" })
/// }
/// ```
#[component]
pub async fn input(cx: &Cx, #[default] mut attrs: Attributes) -> Result<impl View> {
    Ok(view! { <input class=(class!(INPUT, attrs.remove("class"))) (attrs)> })
}
