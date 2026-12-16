//! Champ de texte, sur une ou plusieurs lignes, d'après l'exemple de GPUI.

use crate::{MEDIUM, Theme, alpha, hsla, text};
use gpui::{prelude::*, *};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    champ,
    [
        Backspace,
        Delete,
        DeleteWord,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectHome,
        SelectEnd,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        Send,
        Up,
        Down
    ]
);

const CONTEXT: &str = "Champ";

pub fn bind_text_keys(cx: &mut App) {
    let mac = cfg!(target_os = "macos");
    let main = |mac_keys: &'static str, keys: &'static str| if mac { mac_keys } else { keys };
    let on = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, on),
        KeyBinding::new("shift-backspace", Backspace, on),
        KeyBinding::new("delete", Delete, on),
        KeyBinding::new(main("alt-backspace", "ctrl-backspace"), DeleteWord, on),
        KeyBinding::new("left", Left, on),
        KeyBinding::new("right", Right, on),
        KeyBinding::new("shift-left", SelectLeft, on),
        KeyBinding::new("shift-right", SelectRight, on),
        KeyBinding::new("home", Home, on),
        KeyBinding::new("end", End, on),
        KeyBinding::new("shift-home", SelectHome, on),
        KeyBinding::new("shift-end", SelectEnd, on),
        KeyBinding::new(main("cmd-a", "ctrl-a"), SelectAll, on),
        KeyBinding::new(main("cmd-v", "ctrl-v"), Paste, on),
        KeyBinding::new(main("cmd-c", "ctrl-c"), Copy, on),
        KeyBinding::new(main("cmd-x", "ctrl-x"), Cut, on),
        KeyBinding::new("enter", Submit, on),
        KeyBinding::new(main("cmd-enter", "ctrl-enter"), Send, on),
        KeyBinding::new("up", Up, on),
        KeyBinding::new("down", Down, on),
    ]);
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldEvent {
    Changed,
    Submitted,
}

pub struct TextField {
    focus: FocusHandle,
    content: String,
    placeholder: SharedString,
    label: SharedString,
    /// Points à la place des lettres, et copie interdite.
    masked: bool,
    max_chars: usize,
    selected: Range<usize>,
    reversed: bool,
    /// Texte en cours de composition : accent, touche morte, idéogramme.
    marked: Option<Range<usize>>,
    /// Lignes visibles. 1 : Entrée valide au lieu d'aller à la ligne.
    rows: usize,
    layout: Layout,
    bounds: Option<Bounds<Pixels>>,
    scroll: Point<Pixels>,
    selecting: bool,
    theme: Option<Theme>,
}

/// Texte mis en forme : pour chaque paragraphe, son premier octet et sa hauteur dans le champ.
#[derive(Default)]
struct Layout {
    paragraphs: Vec<(usize, Pixels, WrappedLine)>,
    line_height: Pixels,
}

impl Layout {
    fn new(lines: impl IntoIterator<Item = WrappedLine>, line_height: Pixels) -> Self {
        let (mut start, mut y) = (0, px(0.0));
        let place = |line: WrappedLine| {
            let here = (start, y);
            start += line.len() + 1;
            y += line.size(line_height).height;
            (here.0, here.1, line)
        };
        Self { paragraphs: lines.into_iter().map(place).collect(), line_height }
    }

    fn height(&self) -> Pixels {
        self.paragraphs.last().map_or(self.line_height, |(_, y, line)| *y + line.size(self.line_height).height)
    }

    /// Coin haut gauche du caractère à cet endroit du texte.
    fn position(&self, index: usize) -> Point<Pixels> {
        let Some((start, y, line)) = self.paragraphs.iter().rev().find(|(start, ..)| *start <= index) else {
            return Point::default();
        };
        let at = line.position_for_index((index - start).min(line.len()), self.line_height).unwrap_or_default();
        point(at.x, at.y + *y)
    }

    fn index(&self, at: Point<Pixels>) -> usize {
        let y = at.y.clamp(px(0.0), (self.height() - px(1.0)).max(px(0.0)));
        let Some((start, top, line)) = self.paragraphs.iter().rev().find(|(_, top, _)| *top <= y) else { return 0 };
        let inside = line.closest_index_for_position(point(at.x.max(px(0.0)), y - *top), self.line_height);
        start + inside.unwrap_or_else(|i| i).min(line.len())
    }

    /// Rectangles qui couvrent une partie du texte, un par ligne affichée.
    fn areas(&self, range: &Range<usize>, width: Pixels) -> Vec<Bounds<Pixels>> {
        let (from, to) = (self.position(range.start), self.position(range.end));
        let mut areas = Vec::new();
        let mut y = from.y;
        while y <= to.y {
            let left = if y == from.y { from.x } else { px(0.0) };
            let right = if y == to.y { to.x } else { width };
            areas.push(Bounds::from_corners(point(left, y), point(right.max(left), y + self.line_height)));
            y += self.line_height;
        }
        areas
    }
}

impl EventEmitter<FieldEvent> for TextField {}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TextField {
    pub fn new(label: impl Into<SharedString>, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            content: String::new(),
            placeholder: placeholder.into(),
            label: label.into(),
            masked: false,
            max_chars: 2000,
            selected: 0..0,
            reversed: false,
            marked: None,
            rows: 1,
            layout: Layout::default(),
            bounds: None,
            scroll: Point::default(),
            selecting: false,
            theme: None,
        }
    }

    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    /// Texte long : Entrée va à la ligne, Ctrl + Entrée valide.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    /// Un retour à la ligne n'est gardé que dans un texte long.
    fn accepts(&self, c: char) -> bool {
        !c.is_control() || c == '\n' && self.rows > 1
    }

    pub fn max_chars(mut self, max: usize) -> Self {
        self.max_chars = max;
        self
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Remplace tout, sans émettre d'événement.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.content = text.chars().filter(|c| self.accepts(*c)).take(self.max_chars).collect();
        self.selected = self.content.len()..self.content.len();
        self.reversed = false;
        self.marked = None;
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn before(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).rev().find_map(|(i, _)| (i < offset).then_some(i)).unwrap_or(0)
    }

    fn after(&self, offset: usize) -> usize {
        let next = self.content.grapheme_indices(true).find_map(|(i, _)| (i > offset).then_some(i));
        next.unwrap_or(self.content.len())
    }

    fn word_before(&self, offset: usize) -> usize {
        // Dans un champ masqué, un mot trahirait la position des espaces
        if self.masked {
            return 0;
        }
        self.content.unicode_word_indices().rev().find_map(|(i, _)| (i < offset).then_some(i)).unwrap_or(0)
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() { self.before(self.cursor()) } else { self.selected.start };
        self.move_to(to, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() { self.after(self.cursor()) } else { self.selected.end };
        self.move_to(to, window, cx);
    }

    fn erase(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(to, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, text.trim(), window, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let allowed = !self.masked && !self.selected.is_empty();
        if allowed {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected.clone()].to_owned()));
        }
        allowed
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.selecting = true;
        let at = self.index_at(event.position);
        if event.click_count >= 2 {
            self.move_to(0, window, cx);
            self.select_to(self.content.len(), window, cx);
        } else if event.modifiers.shift {
            self.select_to(at, window, cx);
        } else {
            self.move_to(at, window, cx);
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            self.select_to(self.index_at(event.position), window, cx);
        }
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = &self.bounds else { return 0 };
        self.index_in_content(self.layout.index(position - bounds.origin + self.scroll))
    }

    /// Même colonne, une ligne plus haut ou plus bas.
    fn vertical(&mut self, lines: f32, window: &Window, cx: &mut Context<Self>) {
        if self.rows == 1 {
            return;
        }
        let mut at = self.layout.position(self.index_in_shown(self.cursor()));
        at.y += self.layout.line_height * (lines + 0.5);
        let to = match at.y {
            y if y < px(0.0) => 0,
            y if y > self.layout.height() => self.content.len(),
            _ => self.index_in_content(self.layout.index(at)),
        };
        self.move_to(to, window, cx);
    }

    fn line_start(&self) -> usize {
        self.content[..self.cursor()].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        self.content[self.cursor()..].find('\n').map_or(self.content.len(), |i| self.cursor() + i)
    }

    // Le texte affiché diffère du contenu quand il est masqué

    fn shown(&self) -> SharedString {
        if self.masked { "•".repeat(self.content.chars().count()).into() } else { self.content.clone().into() }
    }

    fn index_in_shown(&self, offset: usize) -> usize {
        if self.masked { self.content[..offset].chars().count() * "•".len() } else { offset }
    }

    fn index_in_content(&self, offset: usize) -> usize {
        if !self.masked {
            return offset.min(self.content.len());
        }
        let chars = offset / "•".len();
        self.content.char_indices().nth(chars).map_or(self.content.len(), |(i, _)| i)
    }

    // GPUI compte en UTF-16, comme les systèmes

    fn index_of_utf16(&self, offset: usize) -> usize {
        let mut count = 0;
        self.content
            .char_indices()
            .find_map(|(i, c)| {
                let here = count >= offset;
                count += c.len_utf16();
                here.then_some(i)
            })
            .unwrap_or(self.content.len())
    }

    fn to_utf16(&self, offset: usize) -> usize {
        self.content[..offset].encode_utf16().count()
    }

    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.to_utf16(r.start)..self.to_utf16(r.end)
    }

    fn range_of_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.index_of_utf16(r.start)..self.index_of_utf16(r.end)
    }

    /// Remplace une partie du texte et rend la place occupée par `new`.
    fn splice(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let range = range.map(|r| self.range_of_utf16(&r)).or(self.marked.take()).unwrap_or(self.selected.clone());
        let free =
            self.max_chars.saturating_sub(self.content.chars().count() - self.content[range.clone()].chars().count());
        let new: String = new.chars().filter(|c| self.accepts(*c)).take(free).collect();
        self.content.replace_range(range.clone(), &new);
        range.start..range.start + new.len()
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        // Un mot de passe ne sort pas vers le système de saisie
        if self.masked {
            return None;
        }
        let range = self.range_of_utf16(&range);
        actual.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_owned())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected), reversed: self.reversed })
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = self.range_of_utf16(&range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placed = self.splice(range, new);
        self.selected = placed.end..placed.end;
        self.reversed = false;
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placed = self.splice(range, new);
        self.marked = (!placed.is_empty()).then(|| placed.clone());
        let start = self.to_utf16(placed.start);
        self.selected = selected
            .map(|s| self.range_of_utf16(&(start + s.start..start + s.end)))
            .map(|s| s.start.min(placed.end)..s.end.min(placed.end))
            .unwrap_or(placed.end..placed.end);
        self.reversed = false;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_of_utf16(&range);
        let range = self.index_in_shown(range.start)..self.index_in_shown(range.end);
        let areas = self.layout.areas(&range, bounds.size.width);
        areas.first().map(|a| Bounds::new(a.origin + bounds.origin - self.scroll, a.size))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx).into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.bounds?.localize(&point)?;
        Some(self.to_utf16(self.index_at(point)))
    }
}

/// Dessin du texte, du curseur et de la sélection.
struct Line(Entity<TextField>);

struct Prepared {
    layout: Layout,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    scroll: Point<Pixels>,
}

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = (window.line_height() * self.0.read(cx).rows).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let field = self.0.read(cx);
        let style = window.text_style();
        let empty = field.content.is_empty();
        let shown = if empty { field.placeholder.clone() } else { field.shown() };
        let color = if empty { field.theme.as_ref().map_or(style.color, |t| t.secondary) } else { style.color };
        let accent = field.theme.as_ref().map_or(style.color, |t| hsla(t.accent_text));
        let run = |len, underline| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline,
            strikethrough: None,
        };
        let marked = field
            .marked
            .as_ref()
            .filter(|_| !empty)
            .map(|m| (field.index_in_shown(m.start), field.index_in_shown(m.end)));
        let line_under = Some(UnderlineStyle { color: Some(color), thickness: px(1.0), wavy: false });
        let runs: Vec<TextRun> = match marked {
            Some((a, b)) => vec![run(a, None), run(b - a, line_under), run(shown.len() - b, None)],
            None => vec![run(shown.len(), None)],
        };
        let runs: Vec<TextRun> = runs.into_iter().filter(|r| r.len > 0).collect();
        let size_px = style.font_size.to_pixels(window.rem_size());
        let (rows, line_height) = (field.rows, window.line_height());
        let wrap = (rows > 1).then_some(bounds.size.width - px(3.0));
        let lines = window.text_system().shape_text(shown, size_px, &runs, wrap, None).unwrap_or_default();
        let layout = Layout::new(lines, line_height);

        // Le curseur reste toujours visible dans un texte plus long que le champ
        let at = if empty { Point::default() } else { layout.position(field.index_in_shown(field.cursor())) };
        let width = layout.paragraphs.iter().map(|(.., line)| line.width()).fold(px(0.0), Pixels::max);
        let follow = |old: Pixels, content: Pixels, room: Pixels, from: Pixels, to: Pixels| {
            let longest = if empty { px(0.0) } else { (content - room).max(px(0.0)) };
            old.clamp(px(0.0), longest).min(from).max(to - room)
        };
        let scroll = point(
            if rows > 1 { px(0.0) } else { follow(field.scroll.x, width, bounds.size.width - px(3.0), at.x, at.x) },
            follow(field.scroll.y, layout.height(), bounds.size.height, at.y, at.y + line_height),
        );
        let origin = bounds.origin - scroll;
        let (selection, cursor) = if field.selected.is_empty() || empty {
            (Vec::new(), Some(fill(Bounds::new(origin + at, size(px(2.0), line_height)), accent)))
        } else {
            let range = field.index_in_shown(field.selected.start)..field.index_in_shown(field.selected.end);
            let areas = layout.areas(&range, bounds.size.width);
            let quad = |a: Bounds<Pixels>| fill(Bounds::new(a.origin + origin, a.size), accent.opacity(0.25));
            (areas.into_iter().map(quad).collect(), None)
        };
        Prepared { layout, cursor, selection, scroll }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.0.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            prepared.selection.drain(..).for_each(|quad| window.paint_quad(quad));
            let origin = bounds.origin - prepared.scroll;
            for (_, y, line) in &prepared.layout.paragraphs {
                let at = point(origin.x, origin.y + *y);
                let _ = line.paint(at, prepared.layout.line_height, TextAlign::Left, None, window, cx);
            }
            if focus.is_focused(window)
                && let Some(cursor) = prepared.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        let (layout, scroll) = (std::mem::take(&mut prepared.layout), prepared.scroll);
        self.0.update(cx, |field, _| {
            field.layout = layout;
            field.bounds = Some(bounds);
            field.scroll = scroll;
        });
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        div()
            .id("champ")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(|f, _: &SelectLeft, w, cx| f.select_to(f.before(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &SelectRight, w, cx| f.select_to(f.after(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &SelectHome, w, cx| f.select_to(f.line_start(), w, cx)))
            .on_action(cx.listener(|f, _: &SelectEnd, w, cx| f.select_to(f.line_end(), w, cx)))
            .on_action(cx.listener(|f, _: &Home, w, cx| f.move_to(f.line_start(), w, cx)))
            .on_action(cx.listener(|f, _: &End, w, cx| f.move_to(f.line_end(), w, cx)))
            .on_action(cx.listener(|f, _: &SelectAll, w, cx| {
                f.move_to(0, w, cx);
                f.select_to(f.content.len(), w, cx);
            }))
            .on_action(cx.listener(|f, _: &Backspace, w, cx| f.erase(f.before(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &Delete, w, cx| f.erase(f.after(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &DeleteWord, w, cx| f.erase(f.word_before(f.cursor()), w, cx)))
            .on_action(cx.listener(|f, _: &Copy, _, cx| _ = f.copy(cx)))
            .on_action(cx.listener(|f, _: &Cut, w, cx| {
                if f.copy(cx) {
                    f.replace_text_in_range(None, "", w, cx);
                }
            }))
            .on_action(cx.listener(|f, _: &Submit, w, cx| {
                if f.rows > 1 {
                    f.replace_text_in_range(None, "\n", w, cx);
                } else {
                    cx.emit(FieldEvent::Submitted);
                }
            }))
            .on_action(cx.listener(|_, _: &Send, _, cx| cx.emit(FieldEvent::Submitted)))
            .on_action(cx.listener(|f, _: &Up, w, cx| f.vertical(-1.0, w, cx)))
            .on_action(cx.listener(|f, _: &Down, w, cx| f.vertical(1.0, w, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(|f, _, _, _| f.selecting = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|f, _, _, _| f.selecting = false))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .map(|el| if self.rows > 1 { el.py(px(11.0)) } else { el.h(px(48.0)) })
            .w_full()
            .px(px(16.0))
            .flex()
            .items_center()
            .rounded(px(18.0))
            .border_1()
            .map(|el| match &self.theme {
                Some(t) if focused => el.border_color(hsla(t.accent_text)).bg(alpha(t.accent, 0.08)),
                Some(t) => el.border_color(t.line).bg(t.soft),
                None => el,
            })
            .child(text(17.0, MEDIUM).line_height(px(24.0)).flex_1().min_w_0().child(Line(cx.entity())))
    }
}

/// Champ accompagné de son intitulé.
pub fn text_field(field: &Entity<TextField>, theme: &Theme, cx: &mut App) -> Div {
    let label = field.update(cx, |f, _| {
        f.theme = Some(theme.clone());
        f.label.clone()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(text(15.0, crate::SEMIBOLD).text_color(theme.secondary).child(label))
        .child(field.clone())
}
