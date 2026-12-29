use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, Class, StaticClass, View, class, component, view},
};

/// The visual style of a [`button`].
///
/// [`Default`] is `ButtonVariant::Primary`, used when no variant is given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonVariant {
    /// The primary-filled button for the main action. Use one per screen.
    #[default]
    Primary,
    /// A tinted fill for secondary actions.
    Secondary,
    /// A bordered button for secondary actions.
    Outline,
    /// Underlined text without a fill, for the least important actions.
    Ghost,
    /// A destructive-filled button for actions such as deleting data.
    Destructive,
}

impl ButtonVariant {
    /// Classes for the button variant and its interaction states.
    ///
    /// Each variant sets its own border color. Keep border colors out of the shared
    /// base to avoid conflicting classes.
    fn classes(self) -> StaticClass {
        match self {
            Self::Primary => class!(
                "border-transparent bg-primary text-primary-foreground",
                "hover:bg-primary-hover hover:underline",
                "active:bg-primary-active active:underline",
                "disabled:bg-disabled",
            ),
            Self::Secondary => class!(
                "border-transparent bg-primary-subtle text-primary",
                "hover:bg-primary-subtle-hover hover:text-primary-hover hover:underline",
                "active:bg-primary-subtle-active active:text-primary-active active:underline",
                "disabled:bg-muted disabled:text-disabled",
            ),
            Self::Outline => class!(
                "border-current bg-background text-primary",
                "hover:bg-primary-subtle-hover hover:text-primary-hover hover:underline",
                "active:bg-primary-subtle-active active:text-primary-active active:underline",
                "disabled:text-disabled",
            ),
            Self::Ghost => class!(
                "border-transparent text-primary underline",
                "hover:bg-primary-subtle hover:text-primary-hover hover:decoration-[0.1875rem]",
                "active:bg-primary-subtle-hover active:text-primary-active",
                "disabled:text-disabled",
            ),
            Self::Destructive => class!(
                "border-transparent bg-destructive text-destructive-foreground",
                "hover:bg-destructive-hover hover:underline",
                "active:bg-destructive-active active:underline",
                "disabled:bg-disabled",
            ),
        }
    }
}

/// The size of a [`button`].
///
/// [`Default`] is `ButtonSize::Md`, used when no size is given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonSize {
    /// A compact button.
    Sm,
    /// The standard button size.
    #[default]
    Md,
    /// A prominent button.
    Lg,
    /// A square button sized for a single icon.
    Icon,
}

impl ButtonSize {
    /// Classes for the button dimensions. Text size stays the same across sizes.
    fn classes(self) -> StaticClass {
        match self {
            // Extends the area that responds to a tap to 44px, beyond the visible button.
            Self::Sm => class!(
                "relative min-h-9 min-w-20 gap-1 rounded-md px-3 py-0.5",
                "after:absolute after:inset-x-0 after:top-1/2 after:h-11",
                "after:-translate-y-1/2 after:content-['']",
            ),
            Self::Md => class!("min-h-12 min-w-24 gap-1 rounded-lg px-4 py-2"),
            Self::Lg => class!("min-h-14 min-w-34 gap-1 rounded-lg px-4 py-3"),
            Self::Icon => class!("size-12 rounded-lg"),
        }
    }
}

/// Classes shared by button variants and sizes. A border reserves the same space in
/// every variant.
const BASE: StaticClass = class!(
    "inline-flex shrink-0 items-center justify-center border",
    "text-base leading-none font-bold whitespace-nowrap underline-offset-[0.1875rem]",
    "transition-[color,background-color,border-color] select-none focus-indicator",
    "disabled:pointer-events-none",
);

/// Builds the full class list for a button of the given `variant` and `size`.
///
/// Use it to give button styling to an element that is not a `<button>`, such
/// as a link styled as a button:
///
/// ```ignore
/// view! {
///     <a href="/login" class=(button_variants(ButtonVariant::Outline, ButtonSize::Md))>
///         "Sign in"
///     </a>
/// }
/// ```
#[must_use]
pub fn button_variants(
    variant: ButtonVariant,
    size: ButtonSize,
) -> Class<(StaticClass, StaticClass, StaticClass)> {
    class!(BASE, variant.classes(), size.classes())
}

/// A styled button.
///
/// `variant` defaults to `Primary` and `size` to `Md`. Pass the content as children.
/// `attrs` are forwarded to the `<button>`, with extra classes added to its classes.
/// Use [`button_variants`] to apply the same styling to another element.
///
/// ```ignore
/// view! {
///     button(
///         variant: ButtonVariant::Destructive,
///         attrs: attributes! { type="submit" },
///         "Delete"
///     )
/// }
/// ```
#[component]
pub async fn button(
    cx: &Cx,
    #[default] variant: ButtonVariant,
    #[default] size: ButtonSize,
    #[default] mut attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <button
            class=(class!(
                BASE,
                variant.classes(),
                size.classes(),
                attrs.remove("class"),
            ))
            (attrs)
        >
            (child)
        </button>
    })
}
