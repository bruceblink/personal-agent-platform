//! Shared visual language for the synthetic native workbench.
use super::State;
use pap_domain::TaskState;
use rune::{Color, El, TextStyle, Tx, el, row, text};

pub fn canvas() -> Color {
    Color::srgb(0x1b1d1f)
}
pub fn sidebar() -> Color {
    Color::srgb(0x17191b)
}
pub fn line() -> Color {
    Color::srgb(0x303438)
}
pub fn surface() -> Color {
    Color::srgb(0x25292c)
}
pub fn bright() -> Color {
    Color::srgb(0xf0f2f1)
}
pub fn muted() -> Color {
    Color::srgb(0xa0a8a7)
}
pub fn faint() -> Color {
    Color::srgb(0x939c99)
}
pub fn accent() -> Color {
    Color::srgb(0x82d3b7)
}

pub fn label(value: impl Into<String>, color: Color, size: f32) -> El {
    text(value.into())
        .font(TextStyle::new(size, 450.0))
        .color(color)
}

pub fn divider() -> El {
    el().w_full().h(1.0).fill(line())
}

pub fn state_color(state: TaskState) -> Color {
    match state {
        TaskState::Running => Color::srgb(0xe9bc70),
        TaskState::Queued => Color::srgb(0x8fb7e8),
        TaskState::Succeeded => accent(),
        TaskState::Failed | TaskState::Rejected | TaskState::OutcomeUnknown => {
            Color::srgb(0xe59188)
        }
        _ => muted(),
    }
}

pub fn status(state: TaskState) -> El {
    let color = state_color(state);
    row()
        .gap(7.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(4.0).fill(color))
        .child(label(pap_rune_du0::client::state_label(state), color, 13.0))
}

// A keyboard-accessible flat row. Focus remains visible on both selected and
// unselected rows; the same control serves pointer and keyboard activation.
pub fn action_row(
    key: String,
    name: &str,
    active: bool,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(9.0)
        .center_y()
        .radius(6.0)
        .fill(if active {
            surface()
        } else {
            Color::TRANSPARENT
        })
        .hover(surface())
        .role("button")
        .label(name)
        .focusable(true)
        .focus_ring(2.0, 1.0, accent())
        .on_press(action)
}
