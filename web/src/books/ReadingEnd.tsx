// SPDX-License-Identifier: AGPL-3.0-or-later

import type { createProgressSaver } from '@cobia/shared/books'
import { Button } from '../components/ui'

type Props = {
  length: number
  finished: boolean
  saver: ReturnType<typeof createProgressSaver>
}

export function ReadingEnd({ length, finished, saver }: Props) {
  if (finished) return <span>The end</span>
  return (
    <Button
      onClick={() => {
        saver.update(length)
        saver.flush()
      }}
    >
      Mark read
    </Button>
  )
}
