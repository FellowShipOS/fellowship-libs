//! Keyboard focus for iced buttons and everyday editable text inputs (DESK-017).
//!
//! iced 0.14's buttons can't take focus, so its `focus_next` only visits text
//! inputs and Tab can't reach a button. [`Focusable`] wraps any control —
//! usually a `button` — and takes part in iced's focus operations: Tab and
//! Shift+Tab ([`next`], [`previous`]) move through text inputs and wrapped
//! controls in reading order, Enter or Space presses the focused one, and a
//! ring shows which one has focus. A click anywhere clears a wrapped
//! control's focus, so the ring is for keyboard use only.
//!
//! [`text_input`] is a drop-in replacement for `iced::widget::text_input` that
//! adds a right-click (and `Menu` / `Shift+F10`) editing context menu,
//! per-field Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`), and middle-click
//! primary-selection paste on ordinary (non-password) fields.
//!
//! The focus wrapper follows libcosmic's focusable button (System76, MIT):
//! the widget's state implements iced's `Focusable` and reports itself from
//! `operate`. Here it is a wrapper, so every app keeps its own buttons and
//! styles.

pub mod text_input;

pub use text_input::{TextInput, text_input};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::operation::{self, Operation, focusable::Count};
use iced::advanced::widget::{Id, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, overlay};
use iced::keyboard::{self, key::Named};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Task, Vector, mouse, touch};

/// Wrap `content` so the keyboard can reach it; `on_press` is what Enter or
/// Space sends while it has focus (normally the button's own message).
pub fn focusable<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    on_press: Option<Message>,
) -> Focusable<'a, Message, Theme, Renderer> {
    Focusable {
        content: content.into(),
        on_press,
        id: None,
        ring: Color::from_rgb8(0xd4, 0xaf, 0x37),
        radius: 8.0,
    }
}

pub struct Focusable<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    on_press: Option<Message>,
    id: Option<Id>,
    ring: Color,
    radius: f32,
}

impl<'a, Message, Theme, Renderer> Focusable<'a, Message, Theme, Renderer> {
    /// An id, so [`focus`] can put the focus here.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// The focus ring's colour (default: aged gold).
    pub fn ring(mut self, colour: Color) -> Self {
        self.ring = colour;
        self
    }

    /// The focus ring's corner radius, to match the control's shape.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct State {
    focused: bool,
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

/// How far outside the control the ring is drawn, and how thick it is.
const RING_GAP: f32 = 3.0;
const RING_WIDTH: f32 = 2.0;

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Focusable<'_, Message, Theme, Renderer>
where
    Message: Clone,
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        // A control with nothing to send (a disabled button) is skipped.
        if self.on_press.is_some() {
            operation.focusable(self.id.as_ref(), layout.bounds(), tree.state.downcast_mut::<State>());
        }
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(&mut tree.children[0], child(layout), renderer, operation);
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            // A click or a touch anywhere: the pointer is in use, so the
            // ring goes (libcosmic does the same).
            Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if state.focused {
                    state.focused = false;
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Enter | Named::Space),
                modifiers,
                ..
            }) if state.focused && !modifiers.control() && !modifiers.alt() && !modifiers.logo() => {
                if let Some(message) = &self.on_press {
                    shell.publish(message.clone());
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.content
            .as_widget_mut()
            .update(&mut tree.children[0], event, child(layout), cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, child(layout), cursor, viewport);
        if tree.state.downcast_ref::<State>().focused {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds().expand(RING_GAP),
                    border: Border { color: self.ring, width: RING_WIDTH, radius: (self.radius + RING_GAP).into() },
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], child(layout), cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], child(layout), renderer, viewport, translation)
    }
}

fn child(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("Focusable has one child")
}

impl<'a, Message, Theme, Renderer> From<Focusable<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(f: Focusable<'a, Message, Theme, Renderer>) -> Self {
        Element::new(f)
    }
}

/// A drop-in for `iced::widget::button` with the same builder methods, whose
/// result the keyboard can reach: `use fellowship_focus::button;` in place of
/// iced's, and every button on the screen joins the Tab order.
pub fn button<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Button<'a, Message, Theme, Renderer>
where
    Theme: iced::widget::button::Catalog + 'a,
    Renderer: renderer::Renderer,
{
    Button { inner: iced::widget::button(content), on_press: None, id: None, ring: None, radius: None }
}

pub struct Button<'a, Message, Theme, Renderer>
where
    Theme: iced::widget::button::Catalog,
    Renderer: renderer::Renderer,
{
    inner: iced::widget::Button<'a, Message, Theme, Renderer>,
    on_press: Option<Message>,
    id: Option<Id>,
    ring: Option<Color>,
    radius: Option<f32>,
}

impl<'a, Message, Theme, Renderer> Button<'a, Message, Theme, Renderer>
where
    Message: Clone,
    Theme: iced::widget::button::Catalog,
    Renderer: renderer::Renderer,
{
    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn on_press(self, message: Message) -> Self {
        self.on_press_maybe(Some(message))
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.inner = self.inner.on_press_maybe(message.clone());
        self.on_press = message;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    pub fn padding<P: Into<iced::Padding>>(mut self, padding: P) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.inner = self.inner.clip(clip);
        self
    }

    #[must_use]
    pub fn style(mut self, style: impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style + 'a) -> Self
    where
        Theme::Class<'a>: From<iced::widget::button::StyleFn<'a, Theme>>,
    {
        self.inner = self.inner.style(style);
        self
    }

    /// The focus ring's colour (default: aged gold).
    pub fn ring(mut self, colour: Color) -> Self {
        self.ring = Some(colour);
        self
    }

    /// The focus ring's corner radius, to match the button's shape.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }
}

impl<'a, Message, Theme, Renderer> From<Button<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: iced::widget::button::Catalog + 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(b: Button<'a, Message, Theme, Renderer>) -> Self {
        let mut f = focusable(b.inner, b.on_press);
        if let Some(id) = b.id {
            f = f.id(id);
        }
        if let Some(c) = b.ring {
            f = f.ring(c);
        }
        if let Some(r) = b.radius {
            f = f.radius(r);
        }
        f.into()
    }
}

/// Which focus slot comes after `focused` among `total`, wrapping round
/// (iced's own `focus_next` stops after the last one).
fn step(count: Count, forward: bool) -> Option<usize> {
    if count.total == 0 {
        return None;
    }
    Some(match (count.focused, forward) {
        (None, true) => 0,
        (None, false) => count.total - 1,
        (Some(i), true) => (i + 1) % count.total,
        (Some(i), false) => (i + count.total - 1) % count.total,
    })
}

struct FocusIndex {
    target: Option<usize>,
    current: usize,
}

impl<T> Operation<T> for FocusIndex {
    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn operation::Focusable) {
        if Some(self.current) == self.target {
            state.focus();
        } else {
            state.unfocus();
        }
        self.current += 1;
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }
}

/// Tab: focus the next text input or [`Focusable`], wrapping round.
pub fn next<Message: Send + 'static>() -> Task<Message> {
    iced::advanced::widget::operate(operation::then(operation::focusable::count(), |count| FocusIndex {
        target: step(count, true),
        current: 0,
    }))
}

/// Shift+Tab: focus the previous one, wrapping round.
pub fn previous<Message: Send + 'static>() -> Task<Message> {
    iced::advanced::widget::operate(operation::then(operation::focusable::count(), |count| FocusIndex {
        target: step(count, false),
        current: 0,
    }))
}

/// Tab within the container with this id only: for apps with several
/// windows (the shell), where iced runs a focus operation over every window.
pub fn next_in<Message: Send + 'static>(container: Id) -> Task<Message> {
    iced::advanced::widget::operate(operation::scope(
        container,
        operation::then(operation::focusable::count(), |count| FocusIndex { target: step(count, true), current: 0 }),
    ))
}

/// Shift+Tab within the container with this id only.
pub fn previous_in<Message: Send + 'static>(container: Id) -> Task<Message> {
    iced::advanced::widget::operate(operation::scope(
        container,
        operation::then(operation::focusable::count(), |count| FocusIndex { target: step(count, false), current: 0 }),
    ))
}

/// Put the focus on the control or text input with this id.
pub fn focus<Message: Send + 'static>(id: Id) -> Task<Message> {
    iced::advanced::widget::operate(operation::focusable::focus(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_wrap_both_ways() {
        let c = |focused, total| Count { focused, total };
        assert_eq!(step(c(None, 0), true), None);
        assert_eq!(step(c(None, 3), true), Some(0));
        assert_eq!(step(c(None, 3), false), Some(2));
        assert_eq!(step(c(Some(0), 3), true), Some(1));
        assert_eq!(step(c(Some(2), 3), true), Some(0));
        assert_eq!(step(c(Some(0), 3), false), Some(2));
        assert_eq!(step(c(Some(1), 3), false), Some(0));
    }
}
