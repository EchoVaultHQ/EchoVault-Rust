//! A native single-line editor. Platform text ranges are UTF-16, while GPUI lays out UTF-8.
use super::*;
use std::{cell::RefCell, ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Search,
    Name,
    List,
}
type FieldLayout = Rc<RefCell<Option<(ShapedLine, Point<Pixels>)>>>;
#[derive(Default)]
pub struct Editor {
    pub active: bool,
    pub text: String,
    anchor: usize,
    caret: usize,
    marked: Option<Range<usize>>,
    layout: FieldLayout,
}
fn byte_at(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        units += c.len_utf16();
        if units > offset {
            return i;
        }
    }
    text.len()
}
fn bytes(text: &str, r: Range<usize>) -> Range<usize> {
    byte_at(text, r.start)..byte_at(text, r.end.max(r.start))
}
fn units(text: &str, r: Range<usize>) -> Range<usize> {
    let start = text[..r.start].encode_utf16().count();
    start..start + text[r].encode_utf16().count()
}
impl Editor {
    pub fn start(&mut self, text: String) {
        self.active = true;
        self.text = text;
        self.anchor = 0;
        self.caret = self.text.len();
        self.marked = None;
    }
    pub fn set(&mut self, text: String) {
        self.start(text);
        self.anchor = self.caret;
    }
    pub fn blur(&mut self) {
        self.active = false;
        self.marked = None;
    }
    pub fn composing(&self) -> bool {
        self.marked.is_some()
    }
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.caret.max(self.anchor)
    }
    fn insert(
        &mut self,
        r: Option<Range<usize>>,
        input: &str,
        composition: bool,
        selection: Option<Range<usize>>,
    ) {
        let range = r
            .map(|r| bytes(&self.text, r))
            .or(self.marked.take())
            .unwrap_or_else(|| self.range());
        let permitted = 512usize.saturating_sub(self.text.len() - range.len());
        let clean: String = input
            .chars()
            .filter(|c| !c.is_control())
            .take(permitted)
            .collect();
        let inserted = &clean[..clean.floor_char_boundary(clean.len().min(permitted))];
        let start = range.start;
        self.text.replace_range(range, inserted);
        self.marked =
            (composition && !inserted.is_empty()).then_some(start..start + inserted.len());
        let selected = selection
            .map(|r| bytes(inserted, r))
            .unwrap_or(inserted.len()..inserted.len());
        self.anchor = start + selected.start;
        self.caret = start + selected.end;
    }
    fn movement(&self, forward: bool) -> usize {
        if forward {
            self.text
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|i| *i > self.caret)
                .unwrap_or(self.text.len())
        } else {
            self.text
                .grapheme_indices(true)
                .rev()
                .map(|(i, _)| i)
                .find(|i| *i < self.caret)
                .unwrap_or(0)
        }
    }
    fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        let layout = self.layout.borrow();
        let (line, origin) = layout.as_ref()?;
        if line.text.as_ref() != self.text {
            return None;
        }
        Some(line.closest_index_for_x(p.x - origin.x))
    }
}
impl Shell {
    pub fn field(&self, target: Target, placeholder: &'static str, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let e = if target == self.input {
            &self.editor
        } else if target == Target::List || (self.input == Target::List && target == Target::Search)
        {
            &self.nav.filter
        } else {
            &self.settings.other
        };
        let text: SharedString = e.text.clone().into();
        let active = e.active;
        let selection = e.range();
        let marked = e.marked.clone();
        let caret = e.caret;
        let layout = e.layout.clone();
        let focus = self.focus.clone();
        let fg = self.color(4);
        let muted = self.color(5);
        let draw = canvas(
            |_, _, _| {},
            move |area, _, w, cx| {
                let style = w.text_style();
                let display = if text.is_empty() {
                    SharedString::from(placeholder)
                } else {
                    text.clone()
                };
                let run = TextRun {
                    len: display.len(),
                    font: style.font(),
                    color: if text.is_empty() { muted } else { fg }.into(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = w.text_system().shape_line(display, px(14.), &[run], None);
                let cursor = line.x_for_index(caret);
                let offset = (cursor + px(3.) - area.size.width).max(px(0.));
                let origin = point(area.origin.x - offset, area.origin.y);
                if active {
                    w.handle_input(&focus, ElementInputHandler::new(area, view), cx);
                    if !selection.is_empty() {
                        let left = line.x_for_index(selection.start);
                        w.paint_quad(fill(
                            Bounds::new(
                                point(origin.x + left, origin.y),
                                size(line.x_for_index(selection.end) - left, area.size.height),
                            ),
                            rgba(0x4499ee66),
                        ));
                    }
                    if let Some(r) = marked {
                        let left = line.x_for_index(r.start);
                        w.paint_quad(fill(
                            Bounds::new(
                                point(origin.x + left, area.bottom() - px(1.)),
                                size(line.x_for_index(r.end) - left, px(1.)),
                            ),
                            fg,
                        ));
                    }
                    w.paint_quad(fill(
                        Bounds::new(
                            point(origin.x + cursor, origin.y),
                            size(px(1.), area.size.height),
                        ),
                        fg,
                    ));
                }
                let _ = line.paint(origin, area.size.height, TextAlign::Left, None, w, cx);
                *layout.borrow_mut() = Some((line, origin));
            },
        )
        .size_full();
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h(px(21.))
            .cursor_text()
            .child(draw)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    if target != Target::List {
                        s.nav.open = None;
                    }
                    s.focus_input(target);
                    let field = &mut s.editor;
                    field.active = true;
                    s.focus.focus(w, cx);
                    if let Some(i) = field.hit(e.position) {
                        field.caret = i;
                        if !e.modifiers.shift {
                            field.anchor = i;
                        }
                    }
                    if e.click_count > 1 {
                        field.anchor = 0;
                        field.caret = field.text.len();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if s.input == target
                    && s.editor.active
                    && e.pressed_button == Some(MouseButton::Left)
                    && let Some(i) = s.editor.hit(e.position)
                {
                    s.editor.caret = i;
                    cx.notify();
                }
            }))
    }
    pub fn edit_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let modified = k.modifiers.control || k.modifiers.platform;
        let mut changed = false;
        match k.key.as_str() {
            "a" if modified => {
                e.anchor = 0;
                e.caret = e.text.len();
            }
            "c" | "x" if modified => {
                if !e.range().is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(e.text[e.range()].to_string()));
                    if k.key == "x" {
                        e.insert(None, "", false, None);
                        changed = true;
                    }
                }
            }
            "v" if modified => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    e.insert(None, &t, false, None);
                    changed = true;
                }
            }
            "left" | "right" | "home" | "end" => {
                let forward = matches!(k.key.as_str(), "right" | "end");
                e.caret = if modified || matches!(k.key.as_str(), "home" | "end") {
                    if forward { e.text.len() } else { 0 }
                } else if !k.modifiers.shift && !e.range().is_empty() {
                    if forward {
                        e.range().end
                    } else {
                        e.range().start
                    }
                } else {
                    e.movement(forward)
                };
                if !k.modifiers.shift {
                    e.anchor = e.caret;
                }
            }
            "backspace" | "delete" => {
                if e.range().is_empty() {
                    e.anchor = e.movement(k.key == "delete");
                }
                e.insert(None, "", false, None);
                changed = true;
            }
            _ => return,
        }
        if changed {
            self.edited(w, cx);
        } else {
            w.notify_text_selection_changed(&self.focus);
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl EntityInputHandler for Shell {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = &self.editor.text;
        let range = bytes(text, r);
        *adjusted = Some(units(text, range.clone()));
        Some(text[range].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let e = &self.editor;
        e.active.then(|| UTF16Selection {
            range: units(&e.text, e.range()),
            reversed: e.caret < e.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let r = bytes(&self.editor.text, r);
        self.editor.anchor = r.start;
        self.editor.caret = r.end;
        w.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.editor.text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor
            .marked
            .clone()
            .map(|r| units(&self.editor.text, r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.marked.take().is_some() {
            self.edited(w, cx);
        }
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.active {
            self.editor.insert(r, text, false, None);
            self.edited(w, cx);
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        sel: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.active {
            self.editor.insert(r, text, true, sel);
            w.notify_text_input_changed(&self.focus);
            cx.notify();
        }
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let e = &self.editor;
        let r = bytes(&e.text, r);
        let layout = e.layout.borrow();
        let (line, origin) = layout.as_ref()?;
        if line.text.as_ref() != e.text && !e.text.is_empty() {
            return None;
        }
        Some(Bounds::from_corners(
            point(origin.x + line.x_for_index(r.start), origin.y),
            point(origin.x + line.x_for_index(r.end), origin.y + px(21.)),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let i = self.editor.hit(p)?;
        Some(units(&self.editor.text, 0..i).end)
    }
}
#[cfg(test)]
mod tests {
    use super::{Editor, bytes, units};
    #[test]
    fn composition_and_utf16_selection() {
        let mut e = Editor::default();
        e.start("🎼A".to_owned());
        e.insert(Some(2..3), "か", true, None);
        e.insert(None, "かな", true, Some(0..2));
        assert_eq!(units(&e.text, e.range()), 2..4);
        e.insert(None, "仮名", false, None);
        assert_eq!(e.text, "🎼仮名");
        assert!(!e.composing());
        assert_eq!(bytes(&e.text, 1..2), 0..4);
        e.start("a\u{301}夜".to_string());
        e.insert(Some(2..3), "", false, None);
        assert_eq!(e.movement(false), 0);
    }
}
