use gpui_kit::*;

use super::Handler;
use crate::{text::Paragraph, theme};

const ROW: f32 = 15.;
/// In the Rusty style, where the rows are round and stand away from the edge.
const RUSTY_ROW: f32 = 20.;
const RUSTY_EDGE: f32 = 3.;

/// The open part of a list.
pub struct Popup<'a> {
    pub id: ElementId,
    pub options: &'a [SharedString],
    pub highlighted: Option<usize>,
    /// Where the closed list is in the window.
    pub owner: Bounds<Pixels>,
    pub scroll: &'a ScrollHandle,
    pub on_pick: Handler<usize>,
    pub on_dismiss: Handler<()>,
}

/// Drawn over everything else: under the owner, or above when there is more room. It scrolls when the window is too
/// small.
pub fn popup(popup: Popup, window: &Window) -> AnyElement {
    let Popup {
        id,
        options,
        highlighted,
        owner,
        scroll,
        on_pick,
        on_dismiss,
    } = popup;
    let is_rusty = theme::is_rusty();
    let (row, edge) = if is_rusty { (RUSTY_ROW, RUSTY_EDGE) } else { (ROW, 0.) };
    let window_height = window.viewport_size().height;
    let below = window_height - owner.bottom();
    let room = below.max(owner.top());
    let wanted = theme::dp(row) * options.len() + theme::dp(2. + 2. * edge);
    let (anchor, corner) = if wanted <= below || below >= owner.top() {
        (Anchor::TopLeft, owner.bottom_left())
    } else {
        (Anchor::BottomLeft, owner.origin)
    };
    let rows = options.iter().enumerate().map(|(index, option)| {
        let active = highlighted == Some(index);
        let on_pick = on_pick.clone();
        let color = if active { theme::on_selection() } else { theme::text() };
        div()
            .id(index)
            .flex_none()
            .h(theme::dp(row))
            .pt(if is_rusty {
                (theme::dp(row) - theme::line_height()) / 2.
            } else {
                theme::dp(1.)
            })
            // The text stands under that of the closed list.
            .px(theme::dp(if is_rusty { 8. - edge } else { 3. }))
            .rounded(theme::radius(0.))
            .overflow_hidden()
            .bg(if active { theme::selection() } else { theme::popup() })
            .hover(|row| if active { row } else { row.bg(theme::row_hover()) })
            // Wide enough never to wrap: the row cuts it.
            .child(div().w(theme::dp(2000.)).child(Paragraph::new(option.clone(), color)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                // The focus stays on the owner.
                window.prevent_default();
                cx.stop_propagation();
                on_pick(index, window, cx);
            })
    });
    let list = div()
        .id(id)
        .occlude()
        .w(owner.size.width)
        .max_h(room)
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .p(theme::dp(edge))
        .rounded(theme::list_radius())
        .bg(theme::popup())
        .border_1()
        .border_color(theme::popup_border())
        .on_mouse_down_out(move |event, window, cx| {
            // A click on the owner closes the list there.
            if !owner.contains(&event.position) {
                on_dismiss((), window, cx);
            }
        })
        .children(rows);
    deferred(anchored().anchor(anchor).position(corner).child(list))
        .with_priority(1)
        .into_any_element()
}

/// The small arrow of lists.
pub fn chevron(enabled: bool) -> impl IntoElement {
    // Those of Rusty Files point both ways.
    let is_rusty = theme::is_rusty();
    let lines: &[[(f32, f32); 3]] = if is_rusty {
        &[[(1., 3.5), (4., 0.5), (7., 3.5)], [(1., 7.5), (4., 10.5), (7., 7.5)]]
    } else {
        &[[(0.5, 0.5), (4.5, 4.5), (8.5, 0.5)]]
    };
    let (right, width, height) = if is_rusty { (7., 8., 11.) } else { (3., 9., 5.) };
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let color = if enabled {
                theme::arrow()
            } else {
                theme::disabled_arrow()
            };
            for line in lines {
                let [from, middle, to] = line.map(|(x, y)| bounds.origin + point(theme::dp(x), theme::dp(y)));
                let mut arrow = PathBuilder::stroke(theme::dp(1.1));
                arrow.move_to(from);
                arrow.line_to(middle);
                arrow.line_to(to);
                if let Ok(arrow) = arrow.build() {
                    window.paint_path(arrow, color);
                }
            }
        },
    )
    .absolute()
    .right(theme::dp(right))
    .w(theme::dp(width))
    .h(theme::dp(height))
}
