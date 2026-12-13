// SPDX-License-Identifier: AGPL-3.0-or-later

//! A modal layer owns pointer input and keyboard focus until it closes.

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, operation, tree};
use iced_core::{
    Event, Length, Rectangle, Renderer as _, Size, Theme, Vector, Widget, keyboard, mouse, overlay, renderer, window,
};
use iced_widget::{Element, Renderer, Widget as _};

pub fn modal<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    layer: Element<'a, Message>,
    close: Message,
) -> Element<'a, Message> {
    Modal { children: [base, layer], close: Some(close) }.boxed()
}

/// `base`, under a modal layer when there is one. `base` keeps its place in the widget tree either
/// way, so opening or closing the layer doesn't reset its state, like a page's scroll position.
pub fn optional<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    layer: Option<(Element<'a, Message>, Message)>,
) -> Element<'a, Message> {
    match layer {
        Some((layer, close)) => modal(base, layer, close),
        None => Modal { children: [base, iced_widget::space().boxed()], close: None }.boxed(),
    }
}

struct Modal<'a, Message> {
    children: [Element<'a, Message>; 2],
    /// What closes the layer, or `None` while there's no layer and `base` gets everything.
    close: Option<Message>,
}

impl<Message> Modal<'_, Message> {
    fn base_cursor(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        if self.close.is_some() { mouse::Cursor::Unavailable } else { cursor }
    }
}

impl<Message> iced_core::widget::Meta for Modal<'_, Message> {}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Modal<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<bool>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(false)
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        for (child, tree) in self.children.iter_mut().zip(&mut tree.children) {
            child.layout(tree, renderer, limits);
        }
        tree.size = layout::atomic(limits, Length::Fill, Length::Fill);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let open = usize::from(self.close.is_some());
        let (layout, tree) = layout.iter_mut(&mut tree.children).nth(open).expect("modal");
        self.children[open].operate(tree, layout, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(close) = self.close.clone() else {
            *tree.state.downcast_mut::<bool>() = false;
            let (layout, tree) = layout.iter_mut(&mut tree.children).next().expect("modal");
            self.children[0].update(tree, event, layout, cursor, renderer, shell, viewport);
            return;
        };
        if shell.is_event_captured() {
            return;
        }
        if !*tree.state.downcast_ref::<bool>() && matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            *tree.state.downcast_mut::<bool>() = true;
            self.operate(
                tree,
                layout,
                viewport,
                renderer,
                &mut operation::focusable::focus::<()>(crate::shell::SEARCH.into()),
            );
        }
        if matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        ) {
            shell.publish(close);
            shell.capture_event();
            return;
        }
        let (layout, tree) = layout.iter_mut(&mut tree.children).nth(1).expect("modal");
        self.children[1].update(tree, event, layout, cursor, renderer, shell, viewport);
        if matches!(event, Event::Keyboard(_) | Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let mut layouts = layout.iter(&tree.children);
        let (base, base_tree) = layouts.next().expect("modal");
        self.children[0].draw(base_tree, renderer, theme, style, base, self.base_cursor(cursor), viewport);
        if self.close.is_none() {
            return;
        }
        let (layer, layer_tree) = layouts.next().expect("modal");
        renderer.with_layer(*viewport, |renderer| {
            self.children[1].draw(layer_tree, renderer, theme, style, layer, cursor, viewport);
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let open = usize::from(self.close.is_some());
        let (layout, tree) = layout.iter(&tree.children).nth(open).expect("modal");
        self.children[open].mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let open = usize::from(self.close.is_some());
        let (layout, tree) = layout.iter_mut(&mut tree.children).nth(open).expect("modal");
        self.children[open].overlay(tree, layout, renderer, viewport, translation, window)
    }
}

#[cfg(test)]
mod tests {
    use iced_core::widget::{Tree, tree};
    use iced_core::{Point, mouse};
    use iced_widget::Widget as _;

    use super::{Modal, optional};

    #[test]
    fn opening_the_layer_keeps_the_base_state() {
        let base = || iced_widget::container(iced_widget::space()).boxed();
        let mut closed = optional::<()>(base(), None);
        let mut state = Tree::new(&closed);
        state.diff(&mut closed);
        state.children[0].state = tree::State::new(7_u8);

        let mut open = optional(base(), Some((iced_widget::space().boxed(), ())));
        state.diff(&mut open);
        assert_eq!(*state.children[0].state.downcast_ref::<u8>(), 7);

        let mut closed = optional(base(), None);
        state.diff(&mut closed);
        assert_eq!(*state.children[0].state.downcast_ref::<u8>(), 7);
    }

    #[test]
    fn open_modal_hides_cursor_from_occluded_base() {
        let live = mouse::Cursor::Available(Point::new(42.0, 24.0));
        let closed =
            Modal::<()> { children: [iced_widget::space().boxed(), iced_widget::space().boxed()], close: None };
        assert_eq!(closed.base_cursor(live), live);

        let open = Modal { children: [iced_widget::space().boxed(), iced_widget::space().boxed()], close: Some(()) };
        assert_eq!(open.base_cursor(live), mouse::Cursor::Unavailable);
    }
}
