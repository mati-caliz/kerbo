use super::element::{Element, GroupMode, LineMode, PrintMode, Start, TagKind};

fn element_will_break(element: &Element) -> bool {
    match element {
        Element::ExpandParent => true,
        Element::Start(Start::Group { mode, .. }) => mode.get() != GroupMode::Flat,
        Element::Line(mode) => matches!(mode, LineMode::Hard | LineMode::Empty),
        Element::Text { width, .. } => width.is_none(),
        Element::Interned(content) => will_break(content),
        Element::BestFitting { variants, .. } => {
            variants.first().is_some_and(|most_flat| will_break(most_flat))
        }
        Element::LineSuffixBoundary
        | Element::Space
        | Element::Token(_)
        | Element::Start(_)
        | Element::End(_) => false,
    }
}

// Si lo escrito tiene algo que obliga a partir la línea: un salto forzado, un texto de varias
// líneas o un grupo marcado para partirse. Lo que va adentro de un sufijo de línea no cuenta.
pub fn will_break(elements: &[Element]) -> bool {
    let mut ignore_depth = 0_usize;
    for element in elements {
        match element {
            Element::Start(Start::LineSuffix { .. } | Start::FitsExpanded { .. }) => {
                ignore_depth = ignore_depth.saturating_add(1);
            }
            Element::End(TagKind::LineSuffix | TagKind::FitsExpanded) => {
                ignore_depth = ignore_depth.saturating_sub(1);
            }
            Element::Space
            | Element::Line(_)
            | Element::ExpandParent
            | Element::LineSuffixBoundary
            | Element::Token(_)
            | Element::Text { .. }
            | Element::Interned(_)
            | Element::BestFitting { .. }
            | Element::Start(_)
            | Element::End(_) => {
                if ignore_depth == 0 && element_will_break(element) {
                    return true;
                }
            }
        }
    }
    false
}

// Cuántos `if_group_breaks` hay abiertos mientras se descarta su contenido.
#[derive(Debug, Default)]
struct Remover {
    cleaned: Vec<Element>,
    dropped_conditional_depth: usize,
}

impl Remover {
    fn drops(&mut self, element: &Element) -> bool {
        if self.dropped_conditional_depth > 0 {
            match element {
                Element::Start(Start::ConditionalContent(_)) => {
                    self.dropped_conditional_depth = self.dropped_conditional_depth.saturating_add(1);
                }
                Element::End(TagKind::ConditionalContent) => {
                    self.dropped_conditional_depth = self.dropped_conditional_depth.saturating_sub(1);
                }
                Element::Space
                | Element::Line(_)
                | Element::ExpandParent
                | Element::LineSuffixBoundary
                | Element::Token(_)
                | Element::Text { .. }
                | Element::Interned(_)
                | Element::BestFitting { .. }
                | Element::Start(_)
                | Element::End(_) => {}
            }
            return true;
        }
        match element {
            Element::Start(Start::ConditionalContent(condition)) => {
                if condition.mode == PrintMode::Expanded {
                    self.dropped_conditional_depth = 1;
                }
                true
            }
            Element::Line(LineMode::Soft)
            | Element::Start(Start::BestFittingEntry)
            | Element::End(TagKind::BestFittingEntry | TagKind::ConditionalContent) => true,
            Element::Space
            | Element::Line(_)
            | Element::ExpandParent
            | Element::LineSuffixBoundary
            | Element::Token(_)
            | Element::Text { .. }
            | Element::Interned(_)
            | Element::BestFitting { .. }
            | Element::Start(_)
            | Element::End(_) => false,
        }
    }

    fn push(&mut self, element: &Element) {
        if self.drops(element) {
            return;
        }
        match element {
            Element::Line(LineMode::SoftOrSpace) => self.cleaned.push(Element::Space),
            Element::Interned(content) => {
                let cleaned = remove_soft_line_breaks(content);
                self.cleaned.push(Element::Interned(cleaned.into()));
            }
            Element::BestFitting { variants, .. } => {
                for inner in variants.first().map(AsRef::as_ref).unwrap_or_default() {
                    self.push(inner);
                }
            }
            Element::Space
            | Element::Line(_)
            | Element::ExpandParent
            | Element::LineSuffixBoundary
            | Element::Token(_)
            | Element::Text { .. }
            | Element::Start(_)
            | Element::End(_) => self.cleaned.push(element.clone()),
        }
    }
}

// `RemoveSoftLinesBuffer` de ruff_formatter: el mismo contenido obligado a quedar en una línea. Los
// saltos blandos desaparecen o pasan a espacios, lo que sólo sale si un grupo se parte se descarta
// y de cada `best_fitting` queda la variante más plana.
pub fn remove_soft_line_breaks(elements: &[Element]) -> Vec<Element> {
    let mut remover = Remover::default();
    for element in elements {
        remover.push(element);
    }
    remover.cleaned
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::{remove_soft_line_breaks, will_break};
    use crate::formatter::document::element::{
        BestFittingMode, Condition, Element, GroupId, GroupMode, LineMode, Start, TagKind,
    };

    fn group(mode: GroupMode) -> Element {
        Element::Start(Start::Group {
            id: None,
            mode: Cell::new(mode),
        })
    }

    fn text(written: &str) -> Element {
        Element::Text {
            text: written.into(),
            width: (!written.contains('\n')).then(|| u32::try_from(written.len()).unwrap_or(u32::MAX)),
        }
    }

    fn best_fitting(variants: Vec<Vec<Element>>) -> Element {
        Element::BestFitting {
            variants: variants.into_iter().map(Vec::into_boxed_slice).collect(),
            mode: BestFittingMode::FirstLine,
        }
    }

    #[test]
    fn hard_breaks_expanded_groups_and_multiline_text_force_a_break() {
        assert!(will_break(&[Element::ExpandParent]));
        assert!(will_break(&[
            group(GroupMode::Expand),
            Element::End(TagKind::Group)
        ]));
        assert!(will_break(&[group(GroupMode::Propagated)]));
        assert!(will_break(&[Element::Line(LineMode::Hard)]));
        assert!(will_break(&[Element::Line(LineMode::Empty)]));
        assert!(will_break(&[text("a\nb")]));
        assert!(will_break(&[Element::Interned(Rc::from(vec![Element::Line(
            LineMode::Hard
        )]))]));
        assert!(will_break(&[best_fitting(vec![
            vec![Element::ExpandParent],
            vec![]
        ])]));
    }

    #[test]
    fn soft_content_does_not_force_a_break() {
        assert!(!will_break(&[
            group(GroupMode::Flat),
            Element::Token("a"),
            Element::Line(LineMode::Soft),
            Element::Line(LineMode::SoftOrSpace),
            Element::Space,
            Element::LineSuffixBoundary,
            text("b"),
            Element::End(TagKind::Group),
        ]));
        assert!(!will_break(&[best_fitting(vec![
            vec![Element::Token("a")],
            vec![Element::ExpandParent]
        ])]));
        assert!(!will_break(&[best_fitting(Vec::new())]));
    }

    #[test]
    fn what_goes_in_a_line_suffix_or_fits_expanded_does_not_count() {
        assert!(!will_break(&[
            Element::Start(Start::LineSuffix { reserved_width: 0 }),
            Element::Line(LineMode::Hard),
            Element::End(TagKind::LineSuffix),
            Element::Start(Start::FitsExpanded {
                condition: None,
                propagate_expand: Cell::new(false),
            }),
            Element::ExpandParent,
            Element::End(TagKind::FitsExpanded),
        ]));
        assert!(will_break(&[
            Element::Start(Start::LineSuffix { reserved_width: 0 }),
            Element::End(TagKind::LineSuffix),
            Element::Line(LineMode::Hard),
        ]));
    }

    #[test]
    fn soft_breaks_disappear_or_become_spaces() {
        assert_eq!(
            remove_soft_line_breaks(&[
                Element::Token("a"),
                Element::Line(LineMode::Soft),
                Element::Line(LineMode::SoftOrSpace),
                Element::Token("b"),
                Element::Line(LineMode::Hard),
            ]),
            vec![
                Element::Token("a"),
                Element::Space,
                Element::Token("b"),
                Element::Line(LineMode::Hard)
            ]
        );
    }

    #[test]
    fn content_for_a_broken_group_is_dropped_even_when_nested() {
        let id = GroupId::new(0);
        assert_eq!(
            remove_soft_line_breaks(&[
                Element::Start(Start::ConditionalContent(Condition::if_group_breaks(id))),
                Element::Token(","),
                Element::Start(Start::ConditionalContent(Condition::if_group_fits_on_line(id))),
                Element::Token("inner"),
                Element::End(TagKind::ConditionalContent),
                Element::Token("still dropped"),
                Element::End(TagKind::ConditionalContent),
                Element::Start(Start::ConditionalContent(Condition::if_group_fits_on_line(id))),
                Element::Token("kept"),
                Element::End(TagKind::ConditionalContent),
            ]),
            vec![Element::Token("kept")]
        );
    }

    #[test]
    fn the_flattest_variant_and_interned_content_are_cleaned_too() {
        assert_eq!(
            remove_soft_line_breaks(&[
                best_fitting(vec![
                    vec![
                        Element::Start(Start::BestFittingEntry),
                        Element::Token("flat"),
                        Element::Line(LineMode::SoftOrSpace),
                        Element::End(TagKind::BestFittingEntry),
                    ],
                    vec![Element::Token("expanded")],
                ]),
                Element::Interned(Rc::from(vec![Element::Line(LineMode::Soft), Element::Token("x")])),
            ]),
            vec![
                Element::Token("flat"),
                Element::Space,
                Element::Interned(Rc::from(vec![Element::Token("x")])),
            ]
        );
        assert_eq!(
            remove_soft_line_breaks(&[best_fitting(Vec::new())]),
            Vec::<Element>::new()
        );
    }
}
