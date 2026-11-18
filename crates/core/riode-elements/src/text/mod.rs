// Responsibility: Text builder definition, constructors, and typography element composition.

mod setters;

use riode_core::dsl::IntoElement;
use riode_core::dsl::core_props::{CoreProps, HasCoreProps};
use riode_core::dsl::element::Element;
use riode_core::dsl::leaf::{LeafBuilder, LeafProps};
use riode_core::foundation::{Color, Material};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::text::leaf::TextLeaf;
use riode_core::text::{FontId, FontStyle, FontVariation, LineHeight, TextAlign, TextConfig, TextDecoration, TextOverflow, TextWrap};
use riode_core::tree::binding::DynamicBindings;
use std::rc::Rc;

#[derive(Clone)]
pub struct TextElement {
    pub props: LeafProps,
    pub content: Prop<String>,
    pub font_id: Option<FontId>,
    pub family: Option<String>,
    pub style: FontStyle,
    pub size: f32,
    pub weight: u16,
    pub variations: Vec<FontVariation>,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub align: TextAlign,
    pub wrap: TextWrap,
    pub decoration: TextDecoration,
    pub overflow: TextOverflow,
    pub max_lines: Option<u32>,
    pub color: Color,
    pub selectable: bool,
    pub selection_fill: Option<Material>,
    pub blend: riode_core::foundation::BlendMode,
}

impl HasCoreProps for TextElement {
    #[inline(always)]
    fn core_props(&self) -> &CoreProps { &self.props.core }
    #[inline(always)]
    fn core_props_mut(&mut self) -> &mut CoreProps { &mut self.props.core }
}

impl LeafBuilder for TextElement {
    fn leaf(&mut self) -> &mut LeafProps { &mut self.props }
}

pub fn text<P: IntoProp<String>>(content: P) -> TextElement {
    TextElement {
        props: LeafProps::default(),
        content: content.into_prop(),
        font_id: None,
        family: None,
        style: FontStyle::Normal,
        size: 14.0,
        weight: 400,
        variations: Vec::new(),
        line_height: LineHeight::Multiple(1.2),
        letter_spacing: 0.0,
        align: TextAlign::Start,
        wrap: TextWrap::Wrap,
        decoration: TextDecoration::NONE,
        overflow: TextOverflow::Clip,
        max_lines: None,
        color: Color::WHITE,
        selectable: false,
        selection_fill: None,
        blend: riode_core::foundation::BlendMode::Normal,
    }
}

pub fn build() -> TextElement {
    text("")
}

impl TextElement {
    pub fn child<P: IntoProp<String>>(mut self, content: P) -> Self {
        self.content = content.into_prop();
        self
    }

    pub fn text<P: IntoProp<String>>(mut self, content: P) -> Self {
        self.content = content.into_prop();
        self
    }

    pub fn into_leaf(self) -> riode_core::dsl::leaf_def::LeafDef {
        let dynamic = self.content.is_dynamic();
        let resolved = match &self.content { Prop::Static(s) => s.clone(), _ => String::new() };
        let config = TextConfig {
            content: resolved,
            font_id: self.font_id,
            family: self.family,
            style: self.style,
            size: self.size,
            weight: self.weight,
            variations: self.variations,
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            align: self.align,
            wrap: self.wrap,
            decoration: self.decoration,
            overflow: self.overflow,
            max_lines: self.max_lines,
            color: self.color,
            selectable: self.selectable,
            selection_fill: self.selection_fill,
        };
        riode_core::dsl::leaf_def::LeafDef {
            props: self.props,
            primitive: Rc::new(TextLeaf::new(config)),
            bindings: DynamicBindings { content: self.content.dynamic_closure(), ..Default::default() },
            dynamic,
        }
    }
}

impl IntoElement for TextElement {
    fn into_element(self) -> Element { Element::new(self.into_leaf()) }
}
