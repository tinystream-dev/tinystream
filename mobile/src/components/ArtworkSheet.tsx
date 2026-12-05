// SPDX-License-Identifier: AGPL-3.0-or-later
// Changing a title's or an episode's artwork (web's ArtworkEditor): a picture
// from the phone, uploaded as it is, or back to the provider's.

import { useMutation, useQueryClient } from '@tanstack/react-query'
import * as ImagePicker from 'expo-image-picker'
import { ImageUp, RotateCcw } from 'lucide-react-native'
import { Fragment, type ReactNode } from 'react'
import { Text, View } from 'react-native'
import { graphql } from '../gql'
import type { TitleArtwork } from '../gql/graphql'
import type { UploadFile } from '../lib/graphql'
import { useApi } from '../session'
import { useTheme } from '../theme/ThemeProvider'
import { DISABLED_OPACITY } from '../theme/materials'
import { toast, toastError } from './Feedback'
import { Sheet } from './Sheet'
import { Press, Rule } from './ui'

const SetTitleArtwork = graphql(`
  mutation SetTitleArtwork($id: Int!, $kind: TitleArtwork!, $image: Upload) {
    setTitleArtwork(id: $id, kind: $kind, image: $image) {
      id
    }
  }
`)

const SetVideoArtwork = graphql(`
  mutation SetVideoArtwork($videoId: Int!, $image: Upload) {
    setVideoArtwork(videoId: $videoId, image: $image) {
      id
    }
  }
`)

export type ArtworkTarget = { target: { titleId: number; kind: TitleArtwork } | { videoId: number }; custom: boolean; label: string }

const MAX = 8 * 1024 * 1024

/** Picks a picture from the phone; null when nothing was picked. */
async function pick(): Promise<UploadFile | null> {
  const r = await ImagePicker.launchImageLibraryAsync({ mediaTypes: ['images'], quality: 1 })
  const a = r.canceled ? null : r.assets[0]
  if (!a) return null
  if (a.fileSize && a.fileSize > MAX) throw new Error('That picture is too big (8 MB at most).')
  const type = a.mimeType ?? 'image/jpeg'
  return { uri: a.uri, name: a.fileName ?? `artwork.${type.split('/')[1] ?? 'jpg'}`, type }
}

export function ArtworkSheet({ open, onClose, items }: { open: boolean; onClose: () => void; items: ArtworkTarget[] }) {
  return (
    <Sheet open={open} onClose={onClose} inset={8}>
      <Text className="font-sans px-3 pb-2 pt-2 text-body font-medium text-ink">Artwork</Text>
      {items.map((i, n) => (
        <Fragment key={i.label}>
          {n > 0 && <Rule />}
          <Editor item={i} onDone={onClose} />
        </Fragment>
      ))}
    </Sheet>
  )
}

function Action({ icon, label, disabled, onPress }: { icon: ReactNode; label: string; disabled: boolean; onPress: () => void }) {
  return (
    <Press
      radius={8}
      disabled={disabled}
      onPress={onPress}
      style={{ opacity: disabled ? DISABLED_OPACITY : 1 }}
      contentStyle={{ height: 44, flexDirection: 'row', alignItems: 'center', gap: 12, paddingHorizontal: 12 }}
    >
      <View style={{ width: 18, alignItems: 'center' }}>{icon}</View>
      <Text className="font-sans flex-1 text-body text-ink-2" numberOfLines={1}>
        {label}
      </Text>
    </Press>
  )
}

function Editor({ item, onDone }: { item: ArtworkTarget; onDone: () => void }) {
  const api = useApi()
  const qc = useQueryClient()
  const { tokens } = useTheme()
  const t = item.target
  const save = useMutation({
    mutationFn: async (image: UploadFile | null) =>
      'titleId' in t ? api.request(SetTitleArtwork, { id: t.titleId, kind: t.kind, image }) : api.request(SetVideoArtwork, { videoId: t.videoId, image }),
    onSuccess: (_, image) => {
      for (const key of ['item', 'home', 'library', 'playback']) void qc.invalidateQueries({ queryKey: [key] })
      toast({ title: image ? `Changed the ${item.label}` : `Reset the ${item.label}`, tone: 'ok' })
      onDone()
    },
    onError: toastError,
  })
  const change = async () => {
    try {
      const file = await pick()
      if (file) save.mutate(file)
    } catch (e) {
      toastError(e)
    }
  }
  return (
    <>
      <Action icon={<ImageUp size={18} color={tokens['ink-3']} />} label={save.isPending ? 'Saving…' : `Change ${item.label}`} disabled={save.isPending} onPress={() => void change()} />
      {item.custom && <Action icon={<RotateCcw size={18} color={tokens['ink-3']} />} label={`Reset ${item.label}`} disabled={save.isPending} onPress={() => save.mutate(null)} />}
    </>
  )
}
