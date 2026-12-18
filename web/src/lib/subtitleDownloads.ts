// SPDX-License-Identifier: AGPL-3.0-or-later

export interface SubtitleDownloadState {
  pending: ReadonlySet<number>
  downloaded: ReadonlySet<number>
}

export function createSubtitleDownloadState(): SubtitleDownloadState {
  return { pending: new Set(), downloaded: new Set() }
}

export function startSubtitleDownload(state: SubtitleDownloadState, fileId: number): SubtitleDownloadState {
  if (state.pending.has(fileId) || state.downloaded.has(fileId)) return state
  const pending = new Set(state.pending)
  pending.add(fileId)
  return { ...state, pending }
}

export function finishSubtitleDownload(state: SubtitleDownloadState, fileId: number, succeeded: boolean): SubtitleDownloadState {
  const pending = new Set(state.pending)
  pending.delete(fileId)
  if (!succeeded) return { ...state, pending }
  const downloaded = new Set(state.downloaded)
  downloaded.add(fileId)
  return { pending, downloaded }
}

export function subtitleDownloadStatus(state: SubtitleDownloadState, fileId: number): 'idle' | 'pending' | 'done' {
  if (state.downloaded.has(fileId)) return 'done'
  if (state.pending.has(fileId)) return 'pending'
  return 'idle'
}
