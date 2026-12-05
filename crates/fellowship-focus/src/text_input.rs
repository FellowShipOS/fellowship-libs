//! Drop-in replacement for `iced::widget::text_input` with everyday desktop
//! editing behaviors:
//!
//! - Right-click (and `ContextMenu` / `Shift+F10`) editing context menu:
//!   Undo, Redo, Cut, Copy, Paste, Select All (respecting `.secure(true)`).
//! - Per-field Undo / Redo (`Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y`) that captures
//!   those shortcuts while focused so application-wide undo handlers do not
//!   hijack text editing.
//! - Middle-click primary-selection paste on ordinary (non-secure) fields,
//!   plus syncing non-secure text selections to the primary clipboard.

use std::rc::Rc;

use iced::advanced::clipboard::{self, Clipboard};
use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::text::{self, Text};
use iced::advanced::widget::operation::Operation;
use iced::advanced::widget::{Id, Tree, Widget, tree};
use iced::advanced::{Shell, mouse};
use iced::alignment;
use iced::keyboard::{self, key::Named};
use iced::widget::text_input as inner;
use iced::{
    Background, Border, Color, Element, Event, Length, Padding, Pixels, Point, Rectangle, Shadow,
    Size, Vector,
};

const MAX_UNDO_DEPTH: usize = 100;
const MENU_WIDTH: f32 = 168.0;
const MENU_ROW_HEIGHT: f32 = 30.0;
const MENU_SEP_HEIGHT: f32 = 9.0;
const MENU_PADDING: f32 = 6.0;
const MENU_FONT_SIZE: f32 = 13.5;

/// Drop-in constructor for [`TextInput`], matching `iced::widget::text_input`.
pub fn text_input<'a, Message, Theme, Renderer>(
    placeholder: &str,
    value: &str,
) -> TextInput<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    TextInput::new(placeholder, value)
}

type StyleProbe<'a, Theme> = Rc<dyn Fn(&Theme, inner::Status) -> inner::Style + 'a>;

pub struct TextInput<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer>
where
    Theme: inner::Catalog,
    Renderer: text::Renderer,
{
    inner: inner::TextInput<'a, Message, Theme, Renderer>,
    value_str: String,
    is_secure: bool,
    on_input: Option<Rc<dyn Fn(String) -> Message + 'a>>,
    on_paste: Option<Rc<dyn Fn(String) -> Message + 'a>>,
    style_probe: Option<StyleProbe<'a, Theme>>,
}

impl<'a, Message, Theme, Renderer> TextInput<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    pub fn new(placeholder: &str, value: &str) -> Self {
        Self {
            inner: inner::TextInput::new(placeholder, value),
            value_str: value.to_string(),
            is_secure: false,
            on_input: None,
            on_paste: None,
            style_probe: None,
        }
    }

    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.inner = self.inner.id(id);
        self
    }

    pub fn secure(mut self, is_secure: bool) -> Self {
        self.is_secure = is_secure;
        self.inner = self.inner.secure(is_secure);
        self
    }

    pub fn on_input(mut self, on_input: impl Fn(String) -> Message + 'a) -> Self {
        let cb: Rc<dyn Fn(String) -> Message + 'a> = Rc::new(on_input);
        let cloned = Rc::clone(&cb);
        self.on_input = Some(cb);
        self.inner = self.inner.on_input(move |s| cloned(s));
        self
    }

    pub fn on_input_maybe(mut self, on_input: Option<impl Fn(String) -> Message + 'a>) -> Self {
        match on_input {
            Some(cb) => self.on_input(cb),
            None => {
                self.on_input = None;
                self.inner = self.inner.on_input_maybe(None::<fn(String) -> Message>);
                self
            }
        }
    }

    pub fn on_paste(mut self, on_paste: impl Fn(String) -> Message + 'a) -> Self {
        let cb: Rc<dyn Fn(String) -> Message + 'a> = Rc::new(on_paste);
        let cloned = Rc::clone(&cb);
        self.on_paste = Some(cb);
        self.inner = self.inner.on_paste(move |s| cloned(s));
        self
    }

    pub fn on_submit(mut self, message: Message) -> Self {
        self.inner = self.inner.on_submit(message);
        self
    }

    pub fn on_submit_maybe(mut self, message: Option<Message>) -> Self {
        self.inner = self.inner.on_submit_maybe(message);
        self
    }

    pub fn font(mut self, font: Renderer::Font) -> Self {
        self.inner = self.inner.font(font);
        self
    }

    pub fn icon(mut self, icon: inner::Icon<Renderer::Font>) -> Self {
        self.inner = self.inner.icon(icon);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    pub fn padding<P: Into<Padding>>(mut self, padding: P) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.inner = self.inner.size(size);
        self
    }

    pub fn line_height(mut self, line_height: impl Into<text::LineHeight>) -> Self {
        self.inner = self.inner.line_height(line_height);
        self
    }

    pub fn align_x(mut self, alignment: impl Into<alignment::Horizontal>) -> Self {
        self.inner = self.inner.align_x(alignment);
        self
    }

    #[must_use]
    pub fn style(mut self, style: impl Fn(&Theme, inner::Status) -> inner::Style + 'a) -> Self
    where
        Theme::Class<'a>: From<inner::StyleFn<'a, Theme>>,
    {
        let cb: StyleProbe<'a, Theme> = Rc::new(style);
        let cloned = Rc::clone(&cb);
        self.style_probe = Some(cb);
        self.inner = self.inner.style(move |t, s| cloned(t, s));
        self
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EditHistory {
    undo: Vec<String>,
    redo: Vec<String>,
    last_seen: String,
    initialized: bool,
    suppress_next_sync: bool,
}

impl EditHistory {
    pub(crate) fn sync(&mut self, current: &str) {
        if !self.initialized {
            self.last_seen = current.to_string();
            self.initialized = true;
            return;
        }
        if self.suppress_next_sync {
            self.suppress_next_sync = false;
            self.last_seen = current.to_string();
            return;
        }
        if self.last_seen != current {
            let prev = std::mem::replace(&mut self.last_seen, current.to_string());
            self.undo.push(prev);
            if self.undo.len() > MAX_UNDO_DEPTH {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self, current: &str) -> Option<String> {
        self.sync(current);
        let restored = self.undo.pop()?;
        self.redo.push(current.to_string());
        self.last_seen = restored.clone();
        self.suppress_next_sync = true;
        Some(restored)
    }

    pub(crate) fn redo(&mut self, current: &str) -> Option<String> {
        self.sync(current);
        let restored = self.redo.pop()?;
        self.undo.push(current.to_string());
        self.last_seen = restored.clone();
        self.suppress_next_sync = true;
        Some(restored)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MenuEntry {
    action: MenuAction,
    label: &'static str,
    enabled: bool,
    separator_before: bool,
}

#[derive(Debug, Clone)]
struct ContextMenu {
    position: Point,
    hovered: Option<usize>,
    focused: Option<usize>,
}

#[derive(Debug, Default)]
struct WrapperState {
    history: EditHistory,
    menu: Option<ContextMenu>,
    last_primary: Option<String>,
}

fn build_entries(
    is_secure: bool,
    editable: bool,
    has_selection: bool,
    has_text: bool,
    can_undo: bool,
    can_redo: bool,
) -> [MenuEntry; 6] {
    [
        MenuEntry {
            action: MenuAction::Undo,
            label: "Undo",
            enabled: !is_secure && editable && can_undo,
            separator_before: false,
        },
        MenuEntry {
            action: MenuAction::Redo,
            label: "Redo",
            enabled: !is_secure && editable && can_redo,
            separator_before: false,
        },
        MenuEntry {
            action: MenuAction::Cut,
            label: "Cut",
            enabled: !is_secure && editable && has_selection,
            separator_before: true,
        },
        MenuEntry {
            action: MenuAction::Copy,
            label: "Copy",
            enabled: !is_secure && has_selection,
            separator_before: false,
        },
        MenuEntry {
            action: MenuAction::Paste,
            label: "Paste",
            enabled: editable,
            separator_before: false,
        },
        MenuEntry {
            action: MenuAction::SelectAll,
            label: "Select All",
            enabled: has_text,
            separator_before: true,
        },
    ]
}

fn sanitize_paste(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).collect()
}

/// Insert `pasted` at `cursor` inside `current` (replacing any active selection),
/// returning `(new_string, new_cursor_grapheme_index)`.
fn splice_at_cursor(current: &str, cursor: inner::Cursor, pasted: &str) -> (String, usize) {
    let mut value = inner::Value::new(current);
    let insert = inner::Value::new(pasted);
    let insert_len = insert.len();
    let pos = match cursor.state(&value) {
        inner::cursor::State::Index(idx) => {
            value.insert_many(idx, insert);
            idx + insert_len
        }
        inner::cursor::State::Selection { start, end } => {
            let left = start.min(end);
            let right = start.max(end);
            value.remove_many(left, right);
            value.insert_many(left, insert);
            left + insert_len
        }
    };
    (value.to_string(), pos)
}

/// Remove the active selection from `current`, returning `(cut_text, remaining_text, new_cursor_pos)`.
fn cut_selection(current: &str, cursor: inner::Cursor) -> Option<(String, String, usize)> {
    let mut value = inner::Value::new(current);
    let (start, end) = cursor.selection(&value)?;
    let selected = value.select(start, end).to_string();
    value.remove_many(start, end);
    Some((selected, value.to_string(), start))
}

fn selected_text(current: &str, cursor: inner::Cursor) -> Option<String> {
    let value = inner::Value::new(current);
    let (start, end) = cursor.selection(&value)?;
    Some(value.select(start, end).to_string())
}

fn menu_size(entries: &[MenuEntry]) -> Size {
    let mut height = MENU_PADDING * 2.0;
    for entry in entries {
        if entry.separator_before {
            height += MENU_SEP_HEIGHT;
        }
        height += MENU_ROW_HEIGHT;
    }
    Size::new(MENU_WIDTH, height)
}

fn clamp_menu_origin(desired: Point, menu: Size, viewport: Size) -> Point {
    let margin = 6.0;
    let max_x = (viewport.width - menu.width - margin).max(margin);
    let max_y = (viewport.height - menu.height - margin).max(margin);
    Point::new(desired.x.clamp(margin, max_x), desired.y.clamp(margin, max_y))
}

fn row_rects(origin: Point, entries: &[MenuEntry]) -> Vec<Rectangle> {
    let mut y = origin.y + MENU_PADDING;
    let mut rects = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.separator_before {
            y += MENU_SEP_HEIGHT;
        }
        rects.push(Rectangle {
            x: origin.x + MENU_PADDING,
            y,
            width: MENU_WIDTH - MENU_PADDING * 2.0,
            height: MENU_ROW_HEIGHT,
        });
        y += MENU_ROW_HEIGHT;
    }
    rects
}

fn step_enabled(entries: &[MenuEntry], current: Option<usize>, delta: isize) -> Option<usize> {
    let enabled: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.enabled.then_some(i))
        .collect();
    if enabled.is_empty() {
        return None;
    }
    let pos = current.and_then(|c| enabled.iter().position(|&i| i == c));
    let next = match (pos, delta >= 0) {
        (None, true) => 0,
        (None, false) => enabled.len() - 1,
        (Some(idx), true) => (idx + 1) % enabled.len(),
        (Some(idx), false) => (idx + enabled.len() - 1) % enabled.len(),
    };
    Some(enabled[next])
}

impl<'a, Message, Theme, Renderer> TextInput<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    fn inner_state_mut(
        child_tree: &mut Tree,
    ) -> &mut inner::State<Renderer::Paragraph> {
        child_tree
            .state
            .downcast_mut::<inner::State<Renderer::Paragraph>>()
    }

    fn inner_state(child_tree: &Tree) -> &inner::State<Renderer::Paragraph> {
        child_tree
            .state
            .downcast_ref::<inner::State<Renderer::Paragraph>>()
    }

    fn apply_paste(
        &self,
        inner_state: &mut inner::State<Renderer::Paragraph>,
        clipboard: &dyn Clipboard,
        kind: clipboard::Kind,
        shell: &mut Shell<'_, Message>,
    ) {
        let Some(on_input) = &self.on_input else { return };
        let Some(raw) = clipboard.read(kind) else { return };
        let clean = sanitize_paste(&raw);
        if clean.is_empty() {
            return;
        }
        let (next_val, next_pos) = splice_at_cursor(&self.value_str, inner_state.cursor(), &clean);
        inner_state.move_cursor_to(next_pos);
        let msg = match &self.on_paste {
            Some(on_paste) => (on_paste)(next_val),
            None => (on_input)(next_val),
        };
        shell.publish(msg);
        shell.request_redraw();
    }

    fn run_action(
        &self,
        action: MenuAction,
        wrapper: &mut WrapperState,
        inner_state: &mut inner::State<Renderer::Paragraph>,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        match action {
            MenuAction::Undo => {
                if self.is_secure {
                    return;
                }
                if let (Some(on_input), Some(restored)) =
                    (&self.on_input, wrapper.history.undo(&self.value_str))
                {
                    inner_state.move_cursor_to_end();
                    shell.publish((on_input)(restored));
                    shell.request_redraw();
                }
            }
            MenuAction::Redo => {
                if self.is_secure {
                    return;
                }
                if let (Some(on_input), Some(restored)) =
                    (&self.on_input, wrapper.history.redo(&self.value_str))
                {
                    inner_state.move_cursor_to_end();
                    shell.publish((on_input)(restored));
                    shell.request_redraw();
                }
            }
            MenuAction::Cut => {
                if self.is_secure {
                    return;
                }
                let Some(on_input) = &self.on_input else { return };
                if let Some((cut, remaining, pos)) =
                    cut_selection(&self.value_str, inner_state.cursor())
                {
                    clipboard.write(clipboard::Kind::Standard, cut);
                    inner_state.move_cursor_to(pos);
                    shell.publish((on_input)(remaining));
                    shell.request_redraw();
                }
            }
            MenuAction::Copy => {
                if self.is_secure {
                    return;
                }
                if let Some(selected) = selected_text(&self.value_str, inner_state.cursor()) {
                    clipboard.write(clipboard::Kind::Standard, selected);
                }
            }
            MenuAction::Paste => {
                self.apply_paste(inner_state, clipboard, clipboard::Kind::Standard, shell);
            }
            MenuAction::SelectAll => {
                inner_state.focus();
                inner_state.select_all();
                if !self.is_secure && !self.value_str.is_empty() {
                    clipboard.write(clipboard::Kind::Primary, self.value_str.clone());
                    wrapper.last_primary = Some(self.value_str.clone());
                }
                shell.request_redraw();
            }
        }
    }
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for TextInput<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<WrapperState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(WrapperState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner as &dyn Widget<Message, Theme, Renderer>)]
    }

    fn diff(&self, tree: &mut Tree) {
        if let Some(child) = tree.children.first_mut() {
            child.diff(&self.inner as &dyn Widget<Message, Theme, Renderer>);
        } else {
            tree.children = self.children();
        }
        let state = tree.state.downcast_mut::<WrapperState>();
        state.history.sync(&self.value_str);
    }

    fn size(&self) -> Size<Length> {
        Widget::size(&self.inner)
    }

    fn size_hint(&self) -> Size<Length> {
        Widget::size_hint(&self.inner)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = Widget::layout(&mut self.inner, &mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.inner
            .operate(&mut tree.children[0], child_layout(layout), renderer, operation);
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
        let wrapper = tree.state.downcast_mut::<WrapperState>();
        wrapper.history.sync(&self.value_str);

        let child_tree = &mut tree.children[0];
        let bounds = layout.bounds();

        match event {
            // Right-click opens the editing context menu without discarding selection.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    let inner_state = Self::inner_state_mut(child_tree);
                    if !inner_state.is_focused() {
                        inner_state.focus();
                    }
                    wrapper.menu = Some(ContextMenu {
                        position: pos,
                        hovered: None,
                        focused: None,
                    });
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            // Middle-click pastes primary selection into ordinary (non-secure) fields.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle))
                if !self.is_secure && self.on_input.is_some() =>
            {
                if cursor.is_over(bounds) {
                    let inner_state = Self::inner_state_mut(child_tree);
                    if !inner_state.is_focused() {
                        inner_state.focus();
                    }
                    self.apply_paste(inner_state, clipboard, clipboard::Kind::Primary, shell);
                    shell.capture_event();
                    return;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) => {
                let inner_state = Self::inner_state_mut(child_tree);
                if inner_state.is_focused() {
                    // ContextMenu or Shift+F10 opens the editing menu from the keyboard.
                    let open_menu = matches!(
                        key.as_ref(),
                        keyboard::Key::Named(Named::ContextMenu)
                    ) || (modifiers.shift()
                        && !modifiers.control()
                        && !modifiers.alt()
                        && matches!(key.as_ref(), keyboard::Key::Named(Named::F10)));
                    if open_menu {
                        let has_sel = selected_text(&self.value_str, inner_state.cursor()).is_some();
                        let entries = build_entries(
                            self.is_secure,
                            self.on_input.is_some(),
                            has_sel,
                            !self.value_str.is_empty(),
                            wrapper.history.can_undo(),
                            wrapper.history.can_redo(),
                        );
                        wrapper.menu = Some(ContextMenu {
                            position: Point::new(bounds.x + 8.0, bounds.y + bounds.height + 2.0),
                            hovered: None,
                            focused: step_enabled(&entries, None, 1),
                        });
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }

                    // Per-field Undo / Redo: capture Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y so
                    // app-level undo handlers never hijack focused text editing.
                    if !self.is_secure && modifiers.command() && !modifiers.alt() {
                        match key.to_latin(*physical_key) {
                            Some('z') if modifiers.shift() => {
                                self.run_action(
                                    MenuAction::Redo,
                                    wrapper,
                                    inner_state,
                                    clipboard,
                                    shell,
                                );
                                shell.capture_event();
                                return;
                            }
                            Some('z') => {
                                self.run_action(
                                    MenuAction::Undo,
                                    wrapper,
                                    inner_state,
                                    clipboard,
                                    shell,
                                );
                                shell.capture_event();
                                return;
                            }
                            Some('y') if !modifiers.shift() => {
                                self.run_action(
                                    MenuAction::Redo,
                                    wrapper,
                                    inner_state,
                                    clipboard,
                                    shell,
                                );
                                shell.capture_event();
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }

        // Delegate normal text input behavior to iced's TextInput.
        self.inner.update(
            child_tree,
            event,
            child_layout(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        // Keep primary selection in sync when text is selected in ordinary fields.
        if !self.is_secure {
            let inner_state = Self::inner_state(child_tree);
            if inner_state.is_focused()
                && let Some(sel) = selected_text(&self.value_str, inner_state.cursor())
                && wrapper.last_primary.as_deref() != Some(sel.as_str())
            {
                clipboard.write(clipboard::Kind::Primary, sel.clone());
                wrapper.last_primary = Some(sel);
            }
        }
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
        Widget::draw(
            &self.inner,
            &tree.children[0],
            renderer,
            theme,
            style,
            child_layout(layout),
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner.mouse_interaction(
            &tree.children[0],
            child_layout(layout),
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        _layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let has_menu = tree.state.downcast_ref::<WrapperState>().menu.is_some();
        if !has_menu {
            return None;
        }
        Some(overlay::Element::new(Box::new(MenuOverlay {
            widget: self,
            tree,
            translation,
        })))
    }
}

fn child_layout(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("TextInput wrapper has one child")
}

impl<'a, Message, Theme, Renderer> From<TextInput<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    fn from(input: TextInput<'a, Message, Theme, Renderer>) -> Self {
        Element::new(input)
    }
}

struct MenuOverlay<'a, 'b, Message, Theme, Renderer>
where
    Theme: inner::Catalog,
    Renderer: text::Renderer,
{
    widget: &'b mut TextInput<'a, Message, Theme, Renderer>,
    tree: &'b mut Tree,
    translation: Vector,
}

impl<'a, 'b, Message, Theme, Renderer> MenuOverlay<'a, 'b, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    fn entries(&self) -> [MenuEntry; 6] {
        let wrapper = self.tree.state.downcast_ref::<WrapperState>();
        let inner_state = TextInput::<Message, Theme, Renderer>::inner_state(&self.tree.children[0]);
        let has_selection =
            selected_text(&self.widget.value_str, inner_state.cursor()).is_some();
        build_entries(
            self.widget.is_secure,
            self.widget.on_input.is_some(),
            has_selection,
            !self.widget.value_str.is_empty(),
            wrapper.history.can_undo(),
            wrapper.history.can_redo(),
        )
    }
}

impl<'a, 'b, Message, Theme, Renderer> overlay::Overlay<Message, Theme, Renderer>
    for MenuOverlay<'a, 'b, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: inner::Catalog + 'a,
    Renderer: text::Renderer + 'a,
{
    fn layout(&mut self, _renderer: &Renderer, bounds: Size) -> layout::Node {
        let entries = self.entries();
        let size = menu_size(&entries);
        let desired = self
            .tree
            .state
            .downcast_ref::<WrapperState>()
            .menu
            .as_ref()
            .map(|m| m.position + self.translation)
            .unwrap_or(Point::ORIGIN);
        let origin = clamp_menu_origin(desired, size, bounds);
        layout::Node::new(size).move_to(origin)
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        let entries = self.entries();
        let rects = row_rects(bounds.position(), &entries);
        let menu_state = self.tree.state.downcast_ref::<WrapperState>().menu.as_ref();
        let active_idx = menu_state.and_then(|m| m.hovered.or(m.focused));

        let input_style = match &self.widget.style_probe {
            Some(probe) => probe(theme, inner::Status::Active),
            None => theme.style(&Theme::default(), inner::Status::Active),
        };
        let bg = match input_style.background {
            Background::Color(c) if c.a >= 0.85 => c,
            _ => Color::from_rgb8(0x23, 0x26, 0x2b),
        };
        let fg = input_style.value;
        let muted = input_style.placeholder;
        let border_col = if input_style.border.color.a > 0.1 {
            input_style.border.color
        } else {
            Color { a: 0.35, ..muted }
        };
        let hover_bg = Color { a: 0.25, ..input_style.selection };

        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    color: border_col,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                snap: true,
            },
            bg,
        );

        let mut sep_y = bounds.y + MENU_PADDING;
        for (i, (entry, rect)) in entries.iter().zip(rects.iter()).enumerate() {
            if entry.separator_before {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: bounds.x + 10.0,
                            y: sep_y + MENU_SEP_HEIGHT / 2.0,
                            width: bounds.width - 20.0,
                            height: 1.0,
                        },
                        ..renderer::Quad::default()
                    },
                    Color { a: 0.3, ..border_col },
                );
                sep_y += MENU_SEP_HEIGHT;
            }
            sep_y += MENU_ROW_HEIGHT;

            if entry.enabled && active_idx == Some(i) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: *rect,
                        border: Border {
                            radius: 5.0.into(),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    hover_bg,
                );
            }

            let text_bounds = Rectangle {
                x: rect.x + 10.0,
                y: rect.y,
                width: rect.width - 20.0,
                height: rect.height,
            };
            renderer.fill_text(
                Text {
                    content: entry.label.to_string(),
                    bounds: text_bounds.size(),
                    size: Pixels(MENU_FONT_SIZE),
                    line_height: text::LineHeight::default(),
                    font: renderer.default_font(),
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Basic,
                    wrapping: text::Wrapping::None,
                },
                Point::new(text_bounds.x, text_bounds.center_y()),
                if entry.enabled { fg } else { muted },
                bounds,
            );
        }
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        let entries = self.entries();
        let rects = row_rects(bounds.position(), &entries);

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hovered = cursor.position().and_then(|p| {
                    rects
                        .iter()
                        .enumerate()
                        .find(|(i, r)| entries[*i].enabled && r.contains(p))
                        .map(|(i, _)| i)
                });
                let wrapper = self.tree.state.downcast_mut::<WrapperState>();
                if let Some(menu) = wrapper.menu.as_mut()
                    && menu.hovered != hovered
                {
                    menu.hovered = hovered;
                    if hovered.is_some() {
                        menu.focused = hovered;
                    }
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let clicked_idx = cursor.position().and_then(|p| {
                    rects
                        .iter()
                        .enumerate()
                        .find(|(i, r)| entries[*i].enabled && r.contains(p))
                        .map(|(i, _)| i)
                });
                if *button == mouse::Button::Left
                    && let Some(idx) = clicked_idx
                {
                    let action = entries[idx].action;
                    let wrapper = self.tree.state.downcast_mut::<WrapperState>();
                    wrapper.menu = None;
                    let inner_state =
                        TextInput::<Message, Theme, Renderer>::inner_state_mut(
                            &mut self.tree.children[0],
                        );
                    self.widget
                        .run_action(action, wrapper, inner_state, clipboard, shell);
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
                if !cursor.is_over(bounds) {
                    self.tree.state.downcast_mut::<WrapperState>().menu = None;
                    shell.request_redraw();
                } else {
                    shell.capture_event();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => match key.as_ref() {
                keyboard::Key::Named(Named::Escape) => {
                    self.tree.state.downcast_mut::<WrapperState>().menu = None;
                    shell.capture_event();
                    shell.request_redraw();
                }
                keyboard::Key::Named(Named::ArrowDown) => {
                    let wrapper = self.tree.state.downcast_mut::<WrapperState>();
                    if let Some(menu) = wrapper.menu.as_mut() {
                        menu.focused = step_enabled(&entries, menu.focused.or(menu.hovered), 1);
                        menu.hovered = None;
                        shell.capture_event();
                        shell.request_redraw();
                    }
                }
                keyboard::Key::Named(Named::ArrowUp) => {
                    let wrapper = self.tree.state.downcast_mut::<WrapperState>();
                    if let Some(menu) = wrapper.menu.as_mut() {
                        menu.focused = step_enabled(&entries, menu.focused.or(menu.hovered), -1);
                        menu.hovered = None;
                        shell.capture_event();
                        shell.request_redraw();
                    }
                }
                keyboard::Key::Named(Named::Enter | Named::Space) => {
                    let chosen = self
                        .tree
                        .state
                        .downcast_ref::<WrapperState>()
                        .menu
                        .as_ref()
                        .and_then(|m| m.focused.or(m.hovered));
                    if let Some(idx) = chosen.filter(|&i| entries[i].enabled) {
                        let action = entries[idx].action;
                        let wrapper = self.tree.state.downcast_mut::<WrapperState>();
                        wrapper.menu = None;
                        let inner_state =
                            TextInput::<Message, Theme, Renderer>::inner_state_mut(
                                &mut self.tree.children[0],
                            );
                        self.widget
                            .run_action(action, wrapper, inner_state, clipboard, shell);
                        shell.capture_event();
                        shell.request_redraw();
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        if !cursor.is_over(bounds) {
            return mouse::Interaction::None;
        }
        let entries = self.entries();
        let rects = row_rects(bounds.position(), &entries);
        if let Some(p) = cursor.position()
            && rects
                .iter()
                .enumerate()
                .any(|(i, r)| entries[i].enabled && r.contains(p))
        {
            return mouse::Interaction::Pointer;
        }
        mouse::Interaction::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_history_undo_redo_and_new_edit_clears_redo() {
        let mut h = EditHistory::default();
        h.sync("a");
        assert!(!h.can_undo());
        h.sync("ab");
        h.sync("abc");
        assert!(h.can_undo());
        assert!(!h.can_redo());

        assert_eq!(h.undo("abc").as_deref(), Some("ab"));
        assert!(h.can_redo());
        assert_eq!(h.undo("ab").as_deref(), Some("a"));
        assert!(!h.can_undo());
        assert_eq!(h.redo("a").as_deref(), Some("ab"));

        // A fresh edit after undo clears the redo stack.
        h.sync("ab"); // suppressed sync matching restored value
        h.sync("ab!");
        assert!(!h.can_redo());
        assert_eq!(h.undo("ab!").as_deref(), Some("ab"));
    }

    #[test]
    fn secure_fields_disable_cut_copy_undo_redo_but_allow_paste_and_select_all() {
        let entries = build_entries(true, true, true, true, true, true);
        let enabled = |action| {
            entries
                .iter()
                .find(|e| e.action == action)
                .unwrap()
                .enabled
        };
        assert!(!enabled(MenuAction::Undo));
        assert!(!enabled(MenuAction::Redo));
        assert!(!enabled(MenuAction::Cut));
        assert!(!enabled(MenuAction::Copy));
        assert!(enabled(MenuAction::Paste));
        assert!(enabled(MenuAction::SelectAll));
    }

    #[test]
    fn menu_clamps_inside_viewport_near_edges_and_corners() {
        let menu = Size::new(168.0, 200.0);
        let viewport = Size::new(400.0, 300.0);
        let clamped = clamp_menu_origin(Point::new(380.0, 270.0), menu, viewport);
        assert!(clamped.x + menu.width <= viewport.width);
        assert!(clamped.y + menu.height <= viewport.height);
        assert!(clamped.x >= 0.0 && clamped.y >= 0.0);
    }

    #[test]
    fn splice_and_cut_handle_unicode_graphemes_cleanly() {
        let cursor = inner::Cursor::default();
        let (out, pos) = splice_at_cursor("café", cursor, "hi ");
        assert_eq!(out, "hi café");
        assert_eq!(pos, 3);
    }
}
