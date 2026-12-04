// SPDX-License-Identifier: AGPL-3.0-or-later

import { type ComponentPropsWithRef, type MouseEvent } from 'react'
import { createLink } from '@tanstack/react-router'

/** Whether some of the text inside `el` is selected, as after dragging across it. */
export function selecting(el: Element) {
  const selection = window.getSelection()
  return !!selection && !selection.isCollapsed && el.contains(selection.anchorNode)
}

/**
 * A link whose text can be selected like any other on the page. Browsers
 * drag links rather than select them, so it can't be dragged out; a click
 * that ends a selection stays on the page, and goes no further than the link,
 * so a row the link sits in doesn't take it either.
 */
export function Anchor({ onClick, ...rest }: ComponentPropsWithRef<'a'>) {
  return (
    <a
      draggable={false}
      onClick={(e: MouseEvent<HTMLAnchorElement>) => {
        if (selecting(e.currentTarget)) (e.preventDefault(), e.stopPropagation())
        else onClick?.(e)
      }}
      {...rest}
    />
  )
}

export const Link = createLink(Anchor)
