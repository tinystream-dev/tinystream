// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { renderToStaticMarkup } from 'react-dom/server'
import { Floating } from '../src/components/ui'

test('Floating renders its content inside the hidden container on initial render so it can be measured', () => {
  const anchor = { top: 700, bottom: 740, left: 100, right: 200, width: 100, height: 40, x: 100, y: 700, toJSON: () => ({}) } as DOMRect
  const html = renderToStaticMarkup(
    <Floating anchor={anchor}>
      <p>Card body</p>
    </Floating>,
  )
  expect(html).toContain('visibility:hidden')
  expect(html).toContain('Card body')
  expect(html).not.toContain('animate-[nudge-')
})
