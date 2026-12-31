use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, StaticClass, View, class, component, view},
};

/// Classes for the table and its cells. The dense spacing suits rows of data. Cells inherit
/// their alignment from the table, so a cell's own `text-right` applies.
const TABLE: StaticClass = class!(
    "stacked-table w-full border-collapse text-left text-dns-16N-130",
    "[&_:is(td,th)]:px-4 [&_:is(td,th)]:py-3 [&_:is(td,th)]:align-baseline",
    "[&_thead_th]:bg-header [&_th]:font-bold [&_th]:whitespace-nowrap",
    "[&_thead_tr]:border-b [&_thead_tr]:border-foreground",
    "[&_tbody_tr]:border-b [&_tbody_tr]:border-border",
);

/// A table of data, whose rows turn into blocks on a narrow screen.
///
/// Pass `<thead>` and `<tbody>` as children, and set `scope` on every `<th>`. Set `data-label`
/// on cells whose value needs its column's heading in such a block. `attrs` adds attributes and
/// classes to the element around the table.
///
/// ```ignore
/// view! {
///     table(
///         <thead><tr><th scope="col">"Name"</th></tr></thead>
///         <tbody><tr><td data-label="Name">"Ada"</td></tr></tbody>
///     )
/// }
/// ```
#[component]
pub async fn table(
    cx: &Cx,
    #[default] mut attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    // `relative` keeps visually hidden text in the cells from widening the page.
    Ok(view! {
        <div
            class=(class!("relative sm:overflow-x-auto", attrs.remove("class")))
            (attrs)
        >
            <table class=(TABLE)>(child)</table>
        </div>
    })
}
