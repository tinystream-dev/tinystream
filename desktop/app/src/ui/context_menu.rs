// SPDX-License-Identifier: AGPL-3.0-or-later

//! A right-click menu anchored at the pointer, with the same material and key navigation as Select.

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Event, Length, Point, Rectangle, Size, Theme, Vector, Widget, keyboard, mouse, overlay, renderer, window,
};
use iced_widget::{Column, Element, Renderer, Widget as _, container};

use super::Look;
use super::controls::{menu_item, panel};
use super::overlay::fit;
use super::popover::Growth;
use super::select::Morph;
use super::text::{self as ty, text};

pub fn context_menu<'a, Message: Clone + 'a>(
    content: Element<'a, Message>,
    items: Vec<(String, Message)>,
    look: &Look,
) -> Element<'a, Message> {
    Context { content, items, look: *look }.boxed()
}
struct Context<'a, Message> {
    content: Element<'a, Message>,
    items: Vec<(String, Message)>,
    look: Look,
}
#[derive(Default)]
struct State {
    /// Where the open menu was asked for.
    at: Option<Point>,
    /// Where the last one was, which it shrinks back into once closed.
    from: Point,
    morph: Option<Morph>,
    active: usize,
}

impl State {
    fn key(&mut self, key: &keyboard::Key, len: usize) -> (bool, Option<usize>) {
        use keyboard::Key;
        use keyboard::key::Named;
        if len == 0 {
            self.at = None;
            return (true, None);
        }
        self.active = self.active.min(len - 1);
        match key {
            Key::Named(Named::ArrowDown) => self.active = (self.active + 1) % len,
            Key::Named(Named::ArrowUp) => self.active = (self.active + len - 1) % len,
            Key::Named(Named::Home) => self.active = 0,
            Key::Named(Named::End) => self.active = len - 1,
            Key::Named(Named::Enter | Named::Space) => {
                self.at = None;
                return (true, Some(self.active));
            },
            Key::Named(Named::Escape | Named::Tab) => self.at = None,
            _ => return (false, None),
        }
        (true, None)
    }
}
impl<Message> iced_core::widget::Meta for Context<'_, Message> {}
impl<Message: Clone> Widget<Message, Theme, Renderer> for Context<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&mut self, tree: &mut Tree) {
        if tree.children.len() != 2 {
            tree.children = vec![Tree::new(&self.content), Tree::empty()];
        }
        tree.children[0].diff::<Message, Theme, Renderer>(&mut self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let size = self.content.size();
        layout::padded(tree, limits, size.width, size.height, 0, |tree, limits| {
            self.content.layout(tree, renderer, limits);
            tree.size
        });
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("menu target");
        self.content.operate(tree, child, viewport, renderer, operation);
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
        let state = tree.state.downcast_mut::<State>();
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)))
            && cursor.is_over(layout.bounds())
            && !self.items.is_empty()
        {
            state.at = cursor.position();
            state.from = state.at.unwrap_or_default();
            state.morph = None;
            state.active = 0;
            shell.capture_event();
            shell.request_redraw();
            return;
        }
        let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("menu target");
        self.content.update(tree, event, child, cursor, renderer, shell, viewport);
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
        let (child, tree) = layout.iter(&tree.children).next().expect("menu target");
        self.content.draw(tree, renderer, theme, style, child, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let (child, tree) = layout.iter(&tree.children).next().expect("menu target");
        self.content.mouse_interaction(tree, child, cursor, viewport, renderer)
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
        let moves = Morph::enabled(&self.look);
        let state = tree.state.downcast_mut::<State>();
        if !moves {
            state.morph = None;
        }
        if state.at.is_none() && state.morph.is_none() {
            let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("menu target");
            return self.content.overlay(tree, child, renderer, viewport, translation, window);
        }
        let at = state.from + translation;
        let active = state.active.min(self.items.len().saturating_sub(1));
        let choices = self.items.iter().enumerate().map(|(i, (label, message))| {
            menu_item(
                None,
                text(label.clone(), ty::S13, self.look.ink),
                None,
                i == active,
                Some(message.clone()),
                &self.look,
            )
        });
        let list = Column::with_children(choices);
        let mut content = if moves {
            container(list).padding(6).width(248).boxed()
        } else {
            panel(list, 12.0, &self.look).padding(6).width(248).boxed()
        };
        let tree = &mut tree.children[1];
        tree.diff::<Message, Theme, Renderer>(&mut content);
        content.layout(tree, renderer, &layout::Limits::new(Size::ZERO, window));
        let size = tree.size;
        let layout = Layout::new(size)
            .move_to(Point::new(fit(at.x, size.width, window.width), fit(at.y, size.height, window.height)));
        // It grows out of the pointer, and shrinks back into it.
        let anchor = Rectangle::new(at, Size::new(1.0, 1.0));
        if moves && state.at.is_some() && state.morph.is_none() {
            let mut morph = Morph::from(anchor);
            morph.target(layout.bounds());
            state.morph = Some(morph);
        }
        let look = self.look;
        vec![overlay::Element::new(Box::new(Menu {
            content,
            tree,
            state,
            layout,
            anchor,
            window,
            look,
            items: &self.items,
        }))]
    }
}

struct Menu<'a, Message> {
    content: Element<'a, Message>,
    tree: &'a mut Tree,
    state: &'a mut State,
    layout: Layout,
    anchor: Rectangle,
    window: Size,
    look: Look,
    items: &'a [(String, Message)],
}

impl<Message> Menu<'_, Message> {
    fn growth(&self) -> Growth<'_, '_, Message> {
        Growth {
            anchor: self.anchor,
            full: self.layout.bounds(),
            morph: self.state.morph.as_ref(),
            open: self.state.at.is_some(),
            window: self.window,
            look: self.look,
            radius: 12.0,
            trigger: None,
        }
    }
}

impl<Message: Clone> iced_core::Overlay<Message, Theme, Renderer> for Menu<'_, Message> {
    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, cursor: mouse::Cursor) {
        self.growth().draw(renderer, theme, style, cursor, &self.content, self.tree, self.layout);
    }

    fn update(
        &mut self,
        event: &Event,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
    ) {
        let open = self.state.at.is_some();
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some(morph) = &mut self.state.morph
        {
            if morph.step(*now, open, self.anchor, self.layout.bounds()) {
                shell.request_redraw();
            } else if !open {
                self.state.morph = None;
                shell.request_redraw();
            }
        }
        if !open {
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = event {
            let (handled, pick) = self.state.key(key, self.items.len());
            if let Some(i) = pick {
                shell.publish(self.items[i].1.clone());
            }
            if handled {
                shell.capture_event();
                shell.request_redraw();
            }
            return;
        }
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) && !cursor.is_over(self.growth().area()) {
            self.state.at = None;
            shell.capture_event();
            shell.request_redraw();
            return;
        }
        let mapped = self.growth().cursor(cursor);
        self.content.update(self.tree, event, self.layout, mapped, renderer, shell, &self.layout.bounds());
        if shell.is_event_captured() && matches!(event, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)))
        {
            self.state.at = None;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(&self, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        let cursor = self.growth().cursor(cursor);
        self.content.mouse_interaction(self.tree, self.layout, cursor, &self.layout.bounds(), renderer)
    }
}

#[cfg(test)]
mod tests {
    use keyboard::Key;
    use keyboard::key::Named;

    use super::*;

    #[test]
    fn initializes_the_targets_entire_widget_tree_before_its_first_layout() {
        let mut widget = context_menu::<()>(
            iced_widget::container(iced_widget::space()).boxed(),
            vec![("Open".into(), ())],
            &Look::default(),
        );
        let mut tree = Tree::new(&widget);
        widget.diff(&mut tree);
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.children[0].children.len(), 1);
    }

    #[test]
    fn keyboard_navigation_closes_when_items_empty() {
        for key in [
            Key::Named(Named::ArrowDown),
            Key::Named(Named::ArrowUp),
            Key::Named(Named::Home),
            Key::Named(Named::End),
            Key::Named(Named::Enter),
            Key::Named(Named::Space),
            Key::Named(Named::Escape),
        ] {
            let mut state = State { at: Some(Point::ORIGIN), active: 3, ..Default::default() };
            assert_eq!(state.key(&key, 0), (true, None));
            assert!(state.at.is_none());
        }
    }

    #[test]
    fn keyboard_navigation_clamps_active_when_items_shrink() {
        let mut state = State { at: Some(Point::ORIGIN), active: 4, ..Default::default() };
        assert_eq!(state.key(&Key::Named(Named::Enter), 2), (true, Some(1)));
        assert!(state.at.is_none());

        let mut state = State { at: Some(Point::ORIGIN), active: 4, ..Default::default() };
        assert_eq!(state.key(&Key::Named(Named::ArrowDown), 2), (true, None));
        assert_eq!(state.active, 0);

        let mut state = State { at: Some(Point::ORIGIN), active: 4, ..Default::default() };
        assert_eq!(state.key(&Key::Named(Named::ArrowUp), 2), (true, None));
        assert_eq!(state.active, 0);

        let mut state = State { at: Some(Point::ORIGIN), active: 4, ..Default::default() };
        assert_eq!(state.key(&Key::Named(Named::Space), 1), (true, Some(0)));
        assert!(state.at.is_none());
    }
}
