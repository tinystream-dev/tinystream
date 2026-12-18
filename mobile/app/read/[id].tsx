// SPDX-License-Identifier: AGPL-3.0-or-later
// The reader, over the tabs. It waits for where the book was left from the
// server rather than the cache: it may have been read on since, elsewhere.

import { useQuery } from '@tanstack/react-query'
import { useLocalSearchParams, useRouter } from 'expo-router'
import { Text, View } from 'react-native'
import { bookQuery, useBookContent } from '../../src/books'
import { Button, ErrorText, Spinner } from '../../src/components/ui'
import { Reader } from '../../src/reader/Reader'
import { useApi } from '../../src/session'

export default function Read() {
  const router = useRouter()
  const params = useLocalSearchParams<{ id: string; quote?: string }>()
  const id = Number(params.id)
  const api = useApi()
  const { data: book, error, refetch, isFetchedAfterMount } = useQuery({ ...bookQuery(api, id), refetchOnMount: 'always' })
  const content = useBookContent(book?.content)

  const failure = error && book === undefined ? error : content.error
  if (book === null || failure)
    return (
      <View className="flex-1 items-center justify-center gap-3 bg-canvas px-8">
        <Text className="font-sans text-center text-[15px] font-medium text-ink">
          {book === null ? "This book isn't here anymore" : book === undefined ? 'Couldn’t load this book' : "This book can't be opened"}
        </Text>
        {failure && <ErrorText>{failure.message}</ErrorText>}
        {book !== null && <Button onPress={() => void (book === undefined ? refetch() : content.refetch())}>Try again</Button>}
        <Button variant="plain" onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))}>
          Back
        </Button>
      </View>
    )
  if (!isFetchedAfterMount || !book || !content.data)
    return (
      <View className="flex-1 items-center justify-center bg-canvas">
        <Spinner size="large" />
      </View>
    )
  return <Reader key={book.id} book={book} doc={content.data} quote={params.quote ? Number(params.quote) : undefined} />
}
