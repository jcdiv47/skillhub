//! The app's tokens: the colors `theme.json` adds to shadcn's roles, the type scale and the
//! motion tokens. Pages read colors through these functions, never as values.

use nsh_base::theme;
use nsh_core::prelude::*;

/// A token of `theme.json`. A misspelled one shows as the destructive color, so it is seen in
/// review rather than hidden.
fn custom(name: &str) -> AdaptiveColor {
    theme().color(name).unwrap_or(theme().destructive)
}

/// Tertiary text: counts, placeholders, chevrons.
pub fn faint() -> AdaptiveColor {
    custom("faint")
}
/// The surface code and file trees sit on.
pub fn code() -> AdaptiveColor {
    custom("code")
}
/// A pressed row or ghost button: a deeper wash than hover's `accent`.
pub fn pressed() -> AdaptiveColor {
    custom("pressed")
}
/// The selected row, a linked chip.
pub fn primary_soft() -> AdaptiveColor {
    custom("primary-soft")
}
pub fn primary_hover() -> AdaptiveColor {
    custom("primary-hover")
}
pub fn primary_active() -> AdaptiveColor {
    custom("primary-active")
}
/// An update waiting.
pub fn warning() -> AdaptiveColor {
    custom("warning")
}
pub fn warning_soft() -> AdaptiveColor {
    custom("warning-soft")
}
/// A broken link's fill.
pub fn destructive_soft() -> AdaptiveColor {
    custom("destructive-soft")
}
pub fn destructive_foreground() -> AdaptiveColor {
    custom("destructive-foreground")
}
/// Behind a dialog.
pub fn scrim() -> AdaptiveColor {
    custom("scrim")
}
/// The shadow of what floats.
pub fn shadow() -> AdaptiveColor {
    custom("shadow")
}

/// The radius of small parts: tags, the file tree's rows.
pub fn radius_sm() -> Points {
    px(theme().number("radius-sm").unwrap_or(4.0))
}
/// The radius of containers: notices, the file viewer, dialogs' parts.
pub fn radius_lg() -> Points {
    px(theme().number("radius-lg").unwrap_or(10.0))
}

/// The type scale: a Mac app's, around a 13 pt body. Text grows with the user's text size.
pub mod size {
    /// Group headers, keys, counts beside a label.
    pub const CAPTION: f32 = 11.0;
    /// Secondary lines, metadata, code.
    pub const SMALL: f32 = 12.0;
    /// Body text and controls.
    pub const BODY: f32 = 13.0;
    /// Section titles, a skill's description.
    pub const LARGE: f32 = 15.0;
    /// A page's title.
    pub const TITLE: f32 = 22.0;
}

/// The motion tokens, in milliseconds.
pub mod motion {
    /// A hover wash, a color change.
    pub const INSTANT: f32 = 120.0;
    /// A press, a control's state.
    pub const FAST: f32 = 180.0;
    /// Moving into place: a selection sliding.
    pub const BASE: f32 = 240.0;
    /// A press settles to this scale.
    pub const PRESS: f32 = 0.97;
    /// An icon button's press.
    pub const PRESS_ICON: f32 = 0.95;
}

/// Type styles on any text or view.
pub trait Type: Styled + Sized {
    fn caption(self) -> Self {
        self.text_size(px(size::CAPTION))
    }
    fn small(self) -> Self {
        self.text_size(px(size::SMALL))
    }
    fn body(self) -> Self {
        self.text_size(px(size::BODY))
    }
    fn large(self) -> Self {
        self.text_size(px(size::LARGE))
    }
    fn title(self) -> Self {
        self.text_size(px(size::TITLE))
            .font_weight(FontWeight::SEMIBOLD)
            .letter_spacing(px(-0.2))
    }
    /// The monospaced family, for paths, commands and commits.
    fn mono(self) -> Self {
        self.font_family(move || theme().font_mono.clone().unwrap_or("monospace".into()))
    }
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
    fn muted(self) -> Self {
        self.text_color(move || theme().muted_foreground)
    }
    fn faint(self) -> Self {
        self.text_color(faint)
    }
}

impl<T: Styled + Sized> Type for T {}
