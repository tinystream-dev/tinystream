// SPDX-License-Identifier: AGPL-3.0-or-later

type DocumentPip = {
  requestWindow: (options: { width: number; height: number }) => Promise<Window>
}

function documentPip() {
  return (window as Window & { documentPictureInPicture?: DocumentPip }).documentPictureInPicture
}

export const canPopOut = () => typeof document !== 'undefined' && !!(documentPip() || document.pictureInPictureEnabled)

/** Move the live video with its subtitle layer, including any canvases created while popped out. */
export class PictureInPicture {
  private closeWindow: (() => void) | null = null
  private opening = false
  private revision = 0

  close() {
    this.revision++
    this.closeWindow?.()
  }

  async toggle(video: HTMLVideoElement, onWindow: (popup: Window | null) => void) {
    if (this.opening || this.closeWindow) return this.close()
    if (document.pictureInPictureElement) return document.exitPictureInPicture()
    const pip = documentPip()
    if (!pip) {
      if (document.pictureInPictureEnabled) await video.requestPictureInPicture()
      return
    }

    const revision = ++this.revision
    this.opening = true
    let popup: Window
    try {
      const ratio = video.videoWidth / video.videoHeight || 16 / 9
      popup = await pip.requestWindow({ width: 480, height: Math.round(480 / ratio) })
    } catch (error) {
      if (revision !== this.revision) return
      if (!document.pictureInPictureEnabled) throw error
      await video.requestPictureInPicture()
      return
    } finally {
      this.opening = false
    }
    const host = video.parentElement
    if (revision !== this.revision || !host?.isConnected || popup.closed) return popup.close()

    const parent = host.parentNode
    if (!parent) return popup.close()
    const next = host.nextSibling
    const { body, head } = popup.document
    const style = popup.document.createElement('style')
    style.textContent = 'body { margin: 0; background: black; overflow: hidden } video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain }'
    head.append(style)
    const restore = () => {
      popup.removeEventListener('pagehide', restore)
      parent.insertBefore(host, next?.parentNode === parent ? next : null)
      this.closeWindow = null
      onWindow(null)
    }
    this.closeWindow = () => {
      restore()
      popup.close()
    }
    popup.addEventListener('pagehide', restore)
    body.append(host)
    onWindow(popup)
  }
}
