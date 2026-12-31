//! The meaning of the bytes at the position.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, Context, Entity, IntoElement as _, ParentElement as _, Styled as _,
    component::{Disableable as _, Sizable as _, button::Button, h_flex, v_flex},
    div,
};
use kogu_files::hex::Values;
use kogu_report::{ReportEvent, ReportView};
use kogu_tool::{Fact, Report, format};
use kogu_ui::elements::caption;

use super::{HexEvent, HexView, Side, segments::segments};

/// The longest selection that the view checks for UTF-8 in each change, in bytes. A longer
/// one gets its check after the click.
const CHECK_LIMIT: u64 = 65_536;

/// Which byte of a number is first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ByteOrder {
    #[default]
    Little,
    Big,
}

/// Lists the values that fit before the end of the file.
fn facts(values: &Values, order: ByteOrder) -> Vec<Fact> {
    let character = values.character.map(|character| {
        let sign = if character.is_control() {
            String::new()
        } else {
            format!("{character} ")
        };
        let code = u32::from(character);
        Fact::new("Character", format!("{sign}(U+{code:04X})"))
    });
    let numbers = values.numbers.iter().filter_map(|number| {
        let value = match order {
            ByteOrder::Little => number.little.clone(),
            ByteOrder::Big => number.big.clone(),
        };
        Some(Fact::new(number.name, value?))
    });
    character.into_iter().chain(numbers).collect()
}

impl HexView {
    /// Writes the panel for the present position.
    pub(super) fn show_values(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected();
        let start = selected.start;
        let values = self
            .content()
            .and_then(|content| content.values(start).ok());
        let values = values.map_or_else(Vec::new, |values| facts(&values, self.order));
        let mut report = Report::new();
        if !values.is_empty() {
            report = report.facts("Values", values);
        }
        let report = report.facts(
            "Position",
            vec![
                Fact::new("Decimal", format::number(start)),
                Fact::new("Hexadecimal", format!("0x{start:x}")),
                Fact::new("Selection", self.selected_count()),
            ],
        );
        self.values_report = Some(Arc::new(report));
        cx.notify();
    }

    pub(super) fn handle_values(
        &mut self,
        _: Entity<ReportView>,
        event: &ReportEvent,
        cx: &mut Context<Self>,
    ) {
        if let ReportEvent::Use(clipping) = event {
            cx.emit(HexEvent::Use(clipping.clone()));
        }
    }

    pub(super) fn set_order(&mut self, order: ByteOrder, cx: &mut Context<Self>) {
        self.order = order;
        self.show_values(cx);
    }

    /// Returns whether the selection can be a text. A long selection can.
    fn can_be_text(&self) -> bool {
        let selected = self.selected();
        if selected.end - selected.start > CHECK_LIMIT {
            return true;
        }
        let bytes = self
            .content()
            .and_then(|content| content.read(selected).ok());
        bytes.is_some_and(|bytes| !bytes.is_empty() && std::str::from_utf8(&bytes).is_ok())
    }

    pub(super) fn render_values(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_empty = self.selected().is_empty();
        let button = |id, label, name: &'static str, side| {
            Button::new(id)
                .outline()
                .small()
                .label(label)
                .accessibility_label(name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.use_selection(side, window, cx);
                }))
        };
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .child(caption("Byte order", cx))
                    .child(segments(
                        "byte-order",
                        "Byte order",
                        &[
                            ("order-little", "Little endian", ByteOrder::Little),
                            ("order-big", "Big endian", ByteOrder::Big),
                        ],
                        self.order,
                        cx.listener(|this, order: &ByteOrder, _, cx| this.set_order(*order, cx)),
                        cx,
                    )),
            )
            .child(div().flex_1().min_h_0().child(self.values.clone()))
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .child(
                        button(
                            "use-text",
                            "Use text in…",
                            "Use the selected text in another tool",
                            Side::Text,
                        )
                        .disabled(!self.can_be_text()),
                    )
                    .child(
                        button(
                            "use-hex",
                            "Use hex in…",
                            "Use the selected numbers in another tool",
                            Side::Hex,
                        )
                        .disabled(is_empty),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use kogu_files::hex::NumberValue;

    use super::*;

    #[test]
    fn the_byte_order_selects_the_numbers() {
        let values = Values {
            numbers: vec![
                NumberValue {
                    name: "UInt16",
                    size: 2,
                    little: Some("256".to_owned()),
                    big: Some("1".to_owned()),
                },
                NumberValue {
                    name: "UInt64",
                    size: 8,
                    little: None,
                    big: None,
                },
            ],
            character: Some('\0'),
        };
        let texts = |order| {
            let facts = facts(&values, order);
            facts.into_iter().map(|fact| fact.value).collect::<Vec<_>>()
        };
        assert_eq!(texts(ByteOrder::Little), ["(U+0000)", "256"]);
        assert_eq!(texts(ByteOrder::Big), ["(U+0000)", "1"]);
    }
}
