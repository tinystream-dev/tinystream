/* eslint-disable */
import * as types from './graphql';



/**
 * Map of all GraphQL operations in the project.
 *
 * This map has several performance disadvantages:
 * 1. It is not tree-shakeable, so it will include all operations in the project.
 * 2. It is not minifiable, so the string of a GraphQL query will be multiple times inside the bundle.
 * 3. It does not support dead code elimination, so it will add unused operations.
 *
 * Therefore it is highly recommended to use the babel or swc plugin for production.
 * Learn more about it here: https://the-guild.dev/graphql/codegen/plugins/presets/preset-client#reducing-bundle-size
 */
type Documents = {
    "fragment Person on User {\n  id\n  username\n  avatar\n}\n\nfragment PermissionsFields on Permissions {\n  allLibraries\n  libraries\n  request\n  autoApprove\n  requestLimit\n  manageRequests\n  manageShows\n  downloads\n  editMetadata\n  watchTogether\n  shareLinks\n  clip\n  clipMaxLength\n  clipLimit\n  clipStorage\n  clipLinks\n  offlineDownloads\n  invite\n  inviteLimit\n  manageExtensions\n}\n\nfragment Viewer on User {\n  ...Person\n  isAdmin\n  permissions {\n    ...PermissionsFields\n  }\n}\n\nfragment Card on Title {\n  id\n  kind\n  library\n  name\n  year\n  poster\n  backdrop\n  watchedCount\n  videoCount\n  progress\n  freshCount\n}\n\nfragment VideoRow on Video {\n  id\n  season\n  episode\n  episodeEnd\n  label\n  name\n  overview\n  still\n  customStill\n  airDate\n  duration\n  position\n  finished\n}\n\nfragment TitleDetail on Title {\n  ...Card\n  posterTint\n  backdropTint\n  customPoster\n  customBackdrop\n  overview\n  genres\n  rating\n  path\n  matchState\n  provider\n  providerId\n  libraryProvider\n  seasons {\n    number\n    name\n    title\n    overview\n    poster\n    episodes {\n      ...VideoRow\n    }\n  }\n  movie {\n    ...VideoRow\n  }\n  nextUp {\n    resuming\n    video {\n      ...VideoRow\n    }\n  }\n}\n\nfragment Playback on Video {\n  id\n  still\n  label\n  name\n  position\n  finished\n  title {\n    id\n    kind\n    name\n    backdrop\n  }\n  previous {\n    id\n    label\n    name\n  }\n  next {\n    id\n    still\n    label\n    name\n  }\n  media {\n    duration\n    video {\n      index\n      codec\n      codecString\n      width\n      height\n      fps\n      bitDepth\n      hdr\n    }\n    audio {\n      index\n      codec\n      codecString\n      channels\n      language\n      title\n      default\n    }\n    subtitles {\n      id\n      codec\n      language\n      title\n      default\n      forced\n      supported\n      image\n    }\n    fonts {\n      index\n      filename\n    }\n    chapters {\n      start\n      end\n      title\n    }\n  }\n}\n\nfragment TranscodingFields on Transcoding {\n  vaapi\n  vaapiError\n  nvenc\n  nvencError\n  softwareH264\n}\n\nfragment DiscoverResultFields on DiscoverResult {\n  category\n  provider\n  id\n  name\n  romaji\n  year\n  poster\n  overview\n  library\n  titleId\n  seriesId\n  monitor\n  requestState\n  because\n}\n\nfragment ClipFields on Clip {\n  id\n  kind\n  screenshot\n  name\n  mine\n  canManage\n  owner {\n    ...Person\n  }\n  source {\n    video {\n      id\n    }\n    title {\n      id\n    }\n    book {\n      id\n      title\n      cover\n      coverTint\n    }\n    name\n    kind\n    label\n    year\n    status\n  }\n  quote {\n    text\n    author\n  }\n  start\n  end\n  audio\n  subtitles\n  quality {\n    height\n    halfRate\n  }\n  state\n  progress\n  error\n  bytes\n  width\n  height\n  fps\n  renderedAt\n  createdAt\n  sharedAt\n  public\n  link\n  linkLive\n  recipients {\n    user {\n      ...Person\n    }\n    sharedAt\n    hidden\n  }\n  file\n  poster\n}\n\nfragment ClipAllowanceFields on ClipAllowance {\n  canClip\n  canLink\n  maxLength\n  bytes\n  rendered\n  storage\n  limit\n  customDefaultFont\n}\n\nfragment NotificationFields on Notification {\n  id\n  kind\n  priority\n  title\n  body\n  image\n  link\n  actor {\n    ...Person\n  }\n  createdAt\n  expiresAt\n  readAt\n}\n\nfragment DownloadFields on Download {\n  category\n  id\n  name\n  seriesId\n  seriesName\n  title {\n    id\n  }\n  poster\n  episodes {\n    season\n    episode\n  }\n  source\n  size\n  savePath\n  state\n  importState\n  importError\n  importMode\n  error\n  addedAt\n  finishedAt\n  importedAt\n  requestedBy {\n    username\n  }\n  live {\n    stage\n    paused\n    progress\n    downloadRate\n    uploadRate\n    done\n    uploaded\n    ratio\n    peers\n    seeds\n    seedingSeconds\n    eta\n    pieces\n  }\n  seedGoal {\n    ratio\n    seconds\n  }\n}\n\nfragment EngineFields on DownloadEngine {\n  version\n  downloadRate\n  uploadRate\n  active\n  killSwitch\n  listening\n  listenError\n  slowHours\n  downloadPath\n}\n\nfragment SeriesEpisodeFields on SeriesEpisode {\n  season\n  episode\n  absolute\n  name\n  airAt\n  aired\n  state\n  attempts\n  searchedAt\n  nextSearch\n  downloadId\n  video {\n    id\n  }\n}\n\nfragment SeedingFields on Seeding {\n  ratio\n  time\n  idle\n  then\n}\n\nfragment SeriesFields on Series {\n  id\n  monitor\n  status\n  next {\n    ...SeriesEpisodeFields\n  }\n  title {\n    id\n  }\n  library\n  managed\n  path\n  name\n  year\n  poster\n  overview\n  provider\n  providerId\n  profile\n  effectiveProfile\n  sources\n  groups\n  aliases\n  knownAs\n  numbering\n  naming\n  style {\n    file\n    folder\n    agreement\n    samples\n  }\n  seeding {\n    ...SeedingFields\n  }\n  scheduleAt\n  addedAt\n  counts {\n    have\n    wanted\n    missing\n    grabbed\n    total\n    upcoming\n    skipped\n  }\n  episodes {\n    ...SeriesEpisodeFields\n  }\n}\n\nfragment ReleaseCandidateFields on ReleaseCandidate {\n  release {\n    title\n    source\n    link\n    infoHash\n    size\n    seeders\n    leechers\n    published\n    page\n  }\n  attributes {\n    group\n    resolution\n    codec\n    source\n    dualAudio\n    version\n    proper\n    tenBit\n  }\n  episodes {\n    season\n    episode\n  }\n  batch\n  verdict {\n    accepted\n    score\n    rejections\n    warnings\n    nonstandard\n  }\n}\n\nfragment CalendarEntryFields on CalendarEntry {\n  seriesId\n  title {\n    id\n  }\n  library\n  show\n  poster\n  backdrop\n  backdropTint\n  monitor\n  season\n  episode\n  absolute\n  name\n  airAt\n  state\n  video {\n    id\n  }\n  download {\n    stage\n    progress\n    downloadRate\n    eta\n  }\n}\n\nfragment SettingsFields on Settings {\n  network {\n    host\n    port\n    cors\n    trustedProxies\n    publicUrl\n  }\n  log {\n    level\n  }\n  scan {\n    watch\n    interval\n  }\n  metadata {\n    tmdbApiKey\n    language\n  }\n  subtitles {\n    apiKey\n    username\n    password\n    languages\n    autoDownload\n  }\n  transcode {\n    hardware\n    vaapiDevice\n    cudaDevice\n  }\n  clips {\n    enabled\n    path\n    publicLinks\n    concurrency\n    maxStorage\n    fontsDir\n    defaultFont\n  }\n  music {\n    onlineLyrics\n    lyricsUrl\n    analyzeLoudness\n  }\n  downloads {\n    path\n    import\n    port\n    upnp\n    dht\n    maxActive\n    downloadLimit\n    uploadLimit\n    slowDownloadLimit\n    slowUploadLimit\n    slowFrom\n    slowTo\n    bindInterface\n    proxy\n    seeding {\n      ...SeedingFields\n    }\n  }\n  automation {\n    defaultMonitor\n    rssInterval\n    retry {\n      every\n      until\n    }\n    renameSuggestions\n  }\n  requests {\n    monitor\n  }\n  signIn {\n    style\n    publicProfiles\n  }\n  smtp {\n    host\n    port\n    security\n    username\n    password\n    from\n  }\n  tailscale {\n    detect\n    socket\n    expose\n    httpsPort\n  }\n  tailscaleStatus {\n    state\n    dnsName\n    ips\n    https\n    funnel\n    url\n    warning\n    serveError\n  }\n  publicUrl\n  sources {\n    name\n    kind\n    url\n    feed\n    apiKey\n    categories\n    enabled\n    downloadPath\n    seeding {\n      ...SeedingFields\n    }\n  }\n  profiles {\n    name\n    resolutions\n    groups\n    require\n    reject\n    minSize\n    maxSize\n    codecs\n    preferDualAudio\n    batches\n    minSeeders\n  }\n  libraries {\n    name\n    path\n    kind\n    metadataProvider\n    managed\n    profile\n    downloadPath\n    resolvedPath\n    exists\n    error\n    titleCount\n    skippedCount\n  }\n  raw\n  error\n  paths {\n    config\n    data\n    log\n  }\n}\n\nfragment MusicTrack on Track {\n  id\n  title\n  artist\n  artists {\n    id\n    name\n  }\n  album\n  albumId\n  albumArtist\n  library\n  disc\n  number\n  year\n  duration\n  codec\n  suffix\n  lossless\n  bitrate\n  sampleRate\n  bitDepth\n  channels\n  size\n  file\n  flac\n  cover\n  coverTint\n  gains {\n    trackGain\n    trackPeak\n    albumGain\n    albumPeak\n    pending\n  }\n  starred\n  rating\n  playCount\n}\n\nfragment AlbumCard on Album {\n  id\n  name\n  artist\n  artists {\n    id\n    name\n  }\n  year\n  cover\n  trackCount\n  duration\n  compilation\n  starred\n  playCount\n  addedAt\n}\n\nfragment ArtistCard on Artist {\n  id\n  name\n  albumCount\n  trackCount\n  cover\n  starred\n}\n\nfragment PlaylistCard on Playlist {\n  id\n  name\n  comment\n  public\n  mine\n  trackCount\n  duration\n  covers\n  owner {\n    id\n    username\n  }\n}\n\nfragment BookCard on Book {\n  id\n  library\n  title\n  authors\n  series\n  seriesIndex\n  year\n  cover\n  length\n  addedAt\n  reading {\n    position\n    progress\n    finished\n    updatedAt\n  }\n}\n\nfragment BookDetail on Book {\n  ...BookCard\n  description\n  publisher\n  published\n  language\n  isbn\n  genres\n  format\n  chapterCount\n  pages\n  rating\n  size\n  provider\n  providerUrl\n  fetched\n  coverTint\n  content\n  files\n  file\n}\n\nfragment QuoteMark on Clip {\n  id\n  name\n  mine\n  canManage\n  public\n  link\n  linkLive\n  createdAt\n  sharedAt\n  owner {\n    ...Person\n  }\n  source {\n    label\n  }\n  quote {\n    text\n    range {\n      start\n      end\n    }\n  }\n  recipients {\n    user {\n      ...Person\n    }\n  }\n}\n\nfragment ExtensionField on FormField {\n  name\n  label\n  help\n  kind\n  range {\n    min\n    max\n    integer\n  }\n  choices {\n    value\n    label\n  }\n  each {\n    kind\n    range {\n      min\n      max\n      integer\n    }\n    choices {\n      value\n      label\n    }\n  }\n  libraries\n  default\n  required\n}\n\nfragment ExtensionViewFields on ExtensionView {\n  extension\n  extensionName\n  nodes {\n    id\n    parent\n    component {\n      __typename\n      ... on ViewSection {\n        title\n        description\n      }\n      ... on ViewList {\n        rows\n      }\n      ... on ViewRow {\n        label\n        detail\n      }\n      ... on ViewText {\n        text\n      }\n      ... on ViewNotice {\n        level\n        text\n      }\n      ... on ViewButton {\n        label\n        action\n        style\n      }\n      ... on ViewInput {\n        value\n        field {\n          ...ExtensionField\n        }\n      }\n    }\n  }\n}\n\nfragment ExtensionSigningFields on ExtensionSigning {\n  author\n  maintainers\n  pinned\n  pinnedAt\n}\n\nfragment InstalledExtensionFields on InstalledExtension {\n  id\n  name\n  version\n  description\n  authors\n  license\n  status\n  problem\n  enabled\n  signing {\n    ...ExtensionSigningFields\n  }\n  capabilities\n  hasSettings\n  installedAt\n  updatedAt\n}\n\nfragment ExtensionPackageFields on ExtensionPackage {\n  token\n  id\n  name\n  version\n  description\n  authors\n  license\n  signing {\n    ...ExtensionSigningFields\n  }\n  installedVersion\n  asks\n  keyChanged\n}": typeof types.PersonFragmentDoc,
    "\n  query Books($library: String!) {\n    books(library: $library) {\n      ...BookCard\n    }\n  }\n": typeof types.BooksDocument,
    "\n  query Book($id: Int!) {\n    book(id: $id) {\n      ...BookDetail\n    }\n  }\n": typeof types.BookDocument,
    "\n  query ReadingNow {\n    readingNow {\n      ...BookCard\n    }\n    newBooks(limit: 18) {\n      library\n      books {\n        ...BookCard\n      }\n    }\n  }\n": typeof types.ReadingNowDocument,
    "\n  mutation SaveReading($id: Int!, $position: Int!, $at: Int!) {\n    saveReading(id: $id, position: $position, at: $at) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n": typeof types.SaveReadingDocument,
    "\n  mutation SetBookFinished($id: Int!, $finished: Boolean!) {\n    setBookFinished(id: $id, finished: $finished) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n": typeof types.SetBookFinishedDocument,
    "\n  mutation RefreshBook($id: Int!) {\n    refreshBook(id: $id) {\n      id\n    }\n  }\n": typeof types.RefreshBookDocument,
    "\n  query BookQuotes($id: Int!) {\n    book(id: $id) {\n      id\n      quotes {\n        ...QuoteMark\n      }\n    }\n  }\n": typeof types.BookQuotesDocument,
    "\n  mutation CreateQuote($input: NewQuote!) {\n    createQuote(input: $input) {\n      ...QuoteMark\n    }\n  }\n": typeof types.CreateQuoteDocument,
    "\n  mutation UpdateQuote($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      id\n    }\n  }\n": typeof types.UpdateQuoteDocument,
    "\n  mutation ShareQuote($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      id\n    }\n  }\n": typeof types.ShareQuoteDocument,
    "\n  mutation DeleteQuote($id: Int!) {\n    deleteClip(id: $id)\n  }\n": typeof types.DeleteQuoteDocument,
    "\n  mutation HideQuote($id: Int!) {\n    hideClip(id: $id)\n  }\n": typeof types.HideQuoteDocument,
    "\n  mutation AddMediaDownload($input: AddMediaDownloadInput!) {\n    addMediaDownload(input: $input) {\n      id\n      name\n    }\n  }\n": typeof types.AddMediaDownloadDocument,
    "\n  query ColorSchemes {\n    colorSchemes {\n      ...SchemeFields\n    }\n  }\n": typeof types.ColorSchemesDocument,
    "\n  query AppearanceSettings {\n    appearanceSettings {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n      mediaTint\n    }\n  }\n": typeof types.AppearanceSettingsDocument,
    "\n  query ServerAppearance {\n    serverAppearance {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n    }\n  }\n": typeof types.ServerAppearanceDocument,
    "\n  mutation SetAppearance($input: AppearanceSettingsInput!) {\n    setAppearance(input: $input) {\n      mode\n    }\n  }\n": typeof types.SetAppearanceDocument,
    "\n  mutation SetServerAppearance($input: ServerAppearanceInput!) {\n    setServerAppearance(input: $input) {\n      style\n    }\n  }\n": typeof types.SetServerAppearanceDocument,
    "\n  mutation SaveScheme($id: String, $input: SchemeInput!) {\n    saveScheme(id: $id, input: $input) {\n      ...SchemeFields\n    }\n  }\n": typeof types.SaveSchemeDocument,
    "\n  mutation ForkScheme($id: String!) {\n    forkScheme(id: $id) {\n      ...SchemeFields\n    }\n  }\n": typeof types.ForkSchemeDocument,
    "\n  mutation ImportScheme($code: String!, $name: String) {\n    importScheme(code: $code, name: $name) {\n      ...SchemeFields\n    }\n  }\n": typeof types.ImportSchemeDocument,
    "\n  mutation DeleteScheme($id: String!) {\n    deleteScheme(id: $id)\n  }\n": typeof types.DeleteSchemeDocument,
    "\n  mutation PublishScheme($id: String!, $published: Boolean!) {\n    publishScheme(id: $id, published: $published) {\n      id\n    }\n  }\n": typeof types.PublishSchemeDocument,
    "\n  query DecodeScheme($code: String!) {\n    decodeScheme(code: $code) {\n      name\n      code\n      palette {\n        tokens {\n          name\n          value\n        }\n        warnings {\n          foreground\n          background\n          ratio\n          minimum\n        }\n      }\n    }\n  }\n": typeof types.DecodeSchemeDocument,
    "\n  mutation SetTitleArtwork($id: Int!, $kind: TitleArtwork!, $image: Upload) {\n    setTitleArtwork(id: $id, kind: $kind, image: $image) {\n      id\n    }\n  }\n": typeof types.SetTitleArtworkDocument,
    "\n  mutation SetVideoArtwork($videoId: Int!, $image: Upload) {\n    setVideoArtwork(videoId: $videoId, image: $image) {\n      id\n    }\n  }\n": typeof types.SetVideoArtworkDocument,
    "\n  mutation SetAvatar($image: Upload!, $userId: Int) {\n    setAvatar(image: $image, userId: $userId) {\n      id\n      avatar\n    }\n  }\n": typeof types.SetAvatarDocument,
    "\n  mutation RemoveAvatar($userId: Int) {\n    removeAvatar(userId: $userId) {\n      id\n      avatar\n    }\n  }\n": typeof types.RemoveAvatarDocument,
    "\n  query ClipStorage {\n    clipStorage {\n      usage {\n        user {\n          ...Person\n        }\n        bytes\n        rendered\n        clips\n        storage\n        limit\n      }\n      publicClips {\n        ...ClipFields\n      }\n      bytes\n      dir\n    }\n  }\n": typeof types.ClipStorageDocument,
    "\n  mutation SaveClipsConfig($clips: ClipsConfigInput!) {\n    updateSettings(patch: { clips: $clips }) {\n      clips {\n        enabled\n      }\n    }\n  }\n": typeof types.SaveClipsConfigDocument,
    "\n  mutation DropClipRenders {\n    dropClipRenders\n  }\n": typeof types.DropClipRendersDocument,
    "\n  mutation UnpublishClip($id: Int!) {\n    updateClip(id: $id, input: { public: false }) {\n      id\n    }\n  }\n": typeof types.UnpublishClipDocument,
    "\n  mutation AdminDeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n": typeof types.AdminDeleteClipDocument,
    "\n  mutation AddSeries($input: NewSeries!) {\n    addSeries(input: $input) {\n      id\n    }\n  }\n": typeof types.AddSeriesDocument,
    "\n  query AiredEpisodes($provider: Provider!, $id: String!) {\n    airedEpisodes(provider: $provider, id: $id)\n  }\n": typeof types.AiredEpisodesDocument,
    "\n  mutation CreateRequest($input: NewRequest!) {\n    createRequest(input: $input) {\n      id\n    }\n  }\n": typeof types.CreateRequestDocument,
    "\n  mutation SaveSection($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n": typeof types.SaveSectionDocument,
    "\n  query SettingsEngine {\n    downloadEngine {\n      downloadPath\n      killSwitch\n    }\n  }\n": typeof types.SettingsEngineDocument,
    "\n  mutation AddSource($input: SourceInput!) {\n    addSource(input: $input) {\n      raw\n    }\n  }\n": typeof types.AddSourceDocument,
    "\n  mutation UpdateSource($name: String!, $input: SourceInput!) {\n    updateSource(name: $name, input: $input) {\n      raw\n    }\n  }\n": typeof types.UpdateSourceDocument,
    "\n  mutation RemoveSource($name: String!) {\n    removeSource(name: $name) {\n      raw\n    }\n  }\n": typeof types.RemoveSourceDocument,
    "\n  query DetectSource($url: String!, $apiKey: String) {\n    detectSource(url: $url, apiKey: $apiKey) {\n      kind\n      url\n      feed\n      name\n      searchable\n      sample {\n        link\n        title\n        size\n        seeders\n        published\n      }\n    }\n  }\n": typeof types.DetectSourceDocument,
    "\n  mutation AddProfile($input: ProfileInput!) {\n    addProfile(input: $input) {\n      raw\n    }\n  }\n": typeof types.AddProfileDocument,
    "\n  mutation UpdateProfile($name: String!, $input: ProfileInput!) {\n    updateProfile(name: $name, input: $input) {\n      raw\n    }\n  }\n": typeof types.UpdateProfileDocument,
    "\n  mutation RemoveProfile($name: String!) {\n    removeProfile(name: $name) {\n      raw\n    }\n  }\n": typeof types.RemoveProfileDocument,
    "\n  query RenameSuggestions {\n    renameSuggestions {\n      id\n      library\n      managed\n      root\n      src\n      dst\n      reason\n      confidence\n    }\n  }\n": typeof types.RenameSuggestionsDocument,
    "\n  query FileHistory {\n    fileHistory {\n      batch\n      label\n      at\n      count\n      undone\n      operations {\n        kind\n        src\n        dst\n      }\n    }\n  }\n": typeof types.FileHistoryDocument,
    "\n  mutation RefreshRenameSuggestions {\n    refreshRenameSuggestions\n  }\n": typeof types.RefreshRenameSuggestionsDocument,
    "\n  query PreviewRenames($ids: [Int!]!) {\n    previewRenames(ids: $ids) {\n      token\n      renames {\n        id\n        moves {\n          src\n          dst\n        }\n        problems\n      }\n    }\n  }\n": typeof types.PreviewRenamesDocument,
    "\n  mutation ApplyRenames($ids: [Int!]!, $previewToken: String!) {\n    applyRenames(ids: $ids, previewToken: $previewToken) {\n      renamed\n      problems\n    }\n  }\n": typeof types.ApplyRenamesDocument,
    "\n  mutation DismissRenames($ids: [Int!]!) {\n    dismissRenames(ids: $ids)\n  }\n": typeof types.DismissRenamesDocument,
    "\n  mutation UndoFileChanges($batch: String!) {\n    undoFileChanges(batch: $batch) {\n      undone\n      problems\n    }\n  }\n": typeof types.UndoFileChangesDocument,
    "\n  query ExtensionContributions {\n    extensionContributions {\n      settingsPages {\n        extension\n        extensionName\n      }\n      userSections {\n        extension\n        extensionName\n      }\n    }\n  }\n": typeof types.ExtensionContributionsDocument,
    "\n  query ExtensionView($extension: String!) {\n    extensionView(extension: $extension) {\n      ...ExtensionViewFields\n    }\n  }\n": typeof types.ExtensionViewDocument,
    "\n  mutation ExtensionAction($extension: String!, $action: String!, $values: JSON!) {\n    extensionAction(extension: $extension, action: $action, values: $values) {\n      kind\n      to\n      message\n      view {\n        ...ExtensionViewFields\n      }\n    }\n  }\n": typeof types.ExtensionActionDocument,
    "\n  query ExtensionSettings($extension: String!) {\n    extensionSettings(extension: $extension) {\n      ...ExtensionSettingsPage\n    }\n  }\n": typeof types.ExtensionSettingsDocument,
    "\n  mutation SaveExtensionSettings($extension: String!, $values: JSON!) {\n    saveExtensionSettings(extension: $extension, values: $values) {\n      ...ExtensionSettingsPage\n    }\n  }\n": typeof types.SaveExtensionSettingsDocument,
    "\n  fragment ExtensionSettingsPage on ExtensionSettings {\n    extension\n    extensionName\n    fields {\n      ...ExtensionField\n    }\n    values\n    secrets {\n      name\n      state\n    }\n  }\n": typeof types.ExtensionSettingsPageFragmentDoc,
    "\n  query NotificationChannels {\n    notificationChannels {\n      ...ChannelFields\n    }\n  }\n": typeof types.NotificationChannelsDocument,
    "\n  mutation SaveNotificationChannel($extension: String!, $recipient: JSON!, $kinds: [NotificationKind!]) {\n    saveNotificationChannel(extension: $extension, recipient: $recipient, kinds: $kinds) {\n      ...ChannelFields\n    }\n  }\n": typeof types.SaveNotificationChannelDocument,
    "\n  mutation RemoveNotificationChannel($extension: String!) {\n    removeNotificationChannel(extension: $extension)\n  }\n": typeof types.RemoveNotificationChannelDocument,
    "\n  fragment ChannelFields on NotificationChannel {\n    extension\n    extensionName\n    on\n    recipient\n    kinds\n    form {\n      ...ExtensionField\n    }\n  }\n": typeof types.ChannelFieldsFragmentDoc,
    "\n  query Invites {\n    invites {\n      id\n      label\n      createdBy\n      expiresAt\n      maxUses\n      uses\n      revoked\n      scope {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n": typeof types.InvitesDocument,
    "\n  mutation CreateInvite($label: String!, $maxUses: Int!, $expiresInHours: Int!, $email: String, $scope: PermissionOverridesInput) {\n    createInvite(label: $label, maxUses: $maxUses, expiresInHours: $expiresInHours, email: $email, scope: $scope) {\n      link\n    }\n  }\n": typeof types.CreateInviteDocument,
    "\n  mutation RevokeInvite($id: Int!) {\n    revokeInvite(id: $id)\n  }\n": typeof types.RevokeInviteDocument,
    "\n  query SignInProfiles {\n    signInProfiles {\n      key\n      avatar\n      passkey\n    }\n  }\n": typeof types.SignInProfilesDocument,
    "\n  mutation Setup($username: String!, $password: String!) {\n    setup(username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": typeof types.SetupDocument,
    "\n  mutation SignIn($username: String, $profile: String, $password: String!) {\n    signIn(username: $username, profile: $profile, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": typeof types.SignInDocument,
    "\n  mutation StartPasskeySignIn($username: String, $profile: String) {\n    startPasskeySignIn(username: $username, profile: $profile) {\n      challenge\n      options\n    }\n  }\n": typeof types.StartPasskeySignInDocument,
    "\n  mutation FinishPasskeySignIn($challenge: String!, $credential: JSON!) {\n    finishPasskeySignIn(challenge: $challenge, credential: $credential) {\n      user {\n        id\n      }\n    }\n  }\n": typeof types.FinishPasskeySignInDocument,
    "\n  query InstalledExtensions {\n    installedExtensions {\n      ...InstalledExtensionFields\n    }\n    keptExtensionData\n  }\n": typeof types.InstalledExtensionsDocument,
    "\n  query InstalledExtension($extension: String!) {\n    installedExtension(extension: $extension) {\n      ...InstalledExtensionFields\n      logs(limit: 200) {\n        id\n        at\n        level\n        message\n      }\n      failedCalls {\n        id\n        kind\n        summary\n        attempts\n        error\n        failedAt\n      }\n    }\n  }\n": typeof types.InstalledExtensionDocument,
    "\n  mutation InspectExtension($file: Upload, $url: String) {\n    inspectExtension(file: $file, url: $url) {\n      ...ExtensionPackageFields\n    }\n  }\n": typeof types.InspectExtensionDocument,
    "\n  mutation InstallExtension($token: String!, $trustNewKey: Boolean!) {\n    installExtension(token: $token, trustNewKey: $trustNewKey) {\n      ...InstalledExtensionFields\n    }\n  }\n": typeof types.InstallExtensionDocument,
    "\n  mutation UninstallExtension($extension: String!, $removeData: Boolean!) {\n    uninstallExtension(extension: $extension, removeData: $removeData)\n  }\n": typeof types.UninstallExtensionDocument,
    "\n  mutation RemoveExtensionData($extension: String!) {\n    removeExtensionData(extension: $extension)\n  }\n": typeof types.RemoveExtensionDataDocument,
    "\n  mutation SetExtensionEnabled($extension: String!, $enabled: Boolean!) {\n    setExtensionEnabled(extension: $extension, enabled: $enabled) {\n      ...InstalledExtensionFields\n    }\n  }\n": typeof types.SetExtensionEnabledDocument,
    "\n  mutation RetryExtensionCall($extension: String!, $call: Int!) {\n    retryExtensionCall(extension: $extension, call: $call)\n  }\n": typeof types.RetryExtensionCallDocument,
    "\n  mutation PinExtensionKey($extension: String!, $key: String!) {\n    pinExtensionKey(extension: $extension, key: $key) {\n      ...InstalledExtensionFields\n    }\n  }\n": typeof types.PinExtensionKeyDocument,
    "\n  mutation UnpinExtensionKey($extension: String!) {\n    unpinExtensionKey(extension: $extension) {\n      ...InstalledExtensionFields\n    }\n  }\n": typeof types.UnpinExtensionKeyDocument,
    "\n  mutation SaveMusicConfig($music: MusicConfigInput!) {\n    updateSettings(patch: { music: $music }) {\n      music {\n        onlineLyrics\n      }\n    }\n  }\n": typeof types.SaveMusicConfigDocument,
    "\n  query AppPasswords {\n    appPasswords {\n      id\n      name\n      createdAt\n      lastUsed\n      client\n    }\n  }\n": typeof types.AppPasswordsDocument,
    "\n  mutation CreateAppPassword($name: String!) {\n    createAppPassword(name: $name) {\n      secret\n      password {\n        id\n        name\n      }\n    }\n  }\n": typeof types.CreateAppPasswordDocument,
    "\n  mutation DeleteAppPassword($id: Int!) {\n    deleteAppPassword(id: $id)\n  }\n": typeof types.DeleteAppPasswordDocument,
    "\n  query Users {\n    users {\n      ...Viewer\n      createdAt\n      lastSeen\n      overrides {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n": typeof types.UsersDocument,
    "\n  mutation SetPermissionDefaults($permissions: PermissionsInput!) {\n    setPermissionDefaults(permissions: $permissions) {\n      ...PermissionsFields\n    }\n  }\n": typeof types.SetPermissionDefaultsDocument,
    "\n  mutation UpdateUser($id: Int!, $input: UserPatch!) {\n    updateUser(id: $id, input: $input) {\n      id\n    }\n  }\n": typeof types.UpdateUserDocument,
    "\n  mutation DeleteUser($id: Int!) {\n    deleteUser(id: $id)\n  }\n": typeof types.DeleteUserDocument,
    "\n  mutation CreateUser($input: NewUser!) {\n    createUser(input: $input) {\n      id\n    }\n  }\n": typeof types.CreateUserDocument,
    "\n  query PermissionDefaults {\n    permissionDefaults {\n      ...PermissionsFields\n    }\n  }\n": typeof types.PermissionDefaultsDocument,
    "\n  query TitleSeries($id: Int!) {\n    title(id: $id) {\n      series {\n        ...SeriesFields\n      }\n    }\n  }\n": typeof types.TitleSeriesDocument,
    "\n  query TitleSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n": typeof types.TitleScheduleDocument,
    "\n  mutation ManageTitle($titleId: Int!) {\n    manageTitle(titleId: $titleId) {\n      id\n    }\n  }\n": typeof types.ManageTitleDocument,
    "\n  mutation UpdateSeries($id: Int!, $patch: SeriesPatch!) {\n    updateSeries(id: $id, patch: $patch) {\n      ...SeriesFields\n    }\n  }\n": typeof types.UpdateSeriesDocument,
    "\n  mutation RefreshSeriesSchedule($id: Int!) {\n    refreshSeriesSchedule(id: $id) {\n      id\n    }\n  }\n": typeof types.RefreshSeriesScheduleDocument,
    "\n  mutation RemoveSeries($id: Int!) {\n    removeSeries(id: $id)\n  }\n": typeof types.RemoveSeriesDocument,
    "\n  query NamingPreview($id: Int!, $file: String!) {\n    series(id: $id) {\n      namingPreview(file: $file) {\n        samples\n        error\n      }\n    }\n  }\n": typeof types.NamingPreviewDocument,
    "\n  query Transfers {\n    downloadEngine {\n      downloadRate\n      killSwitch\n    }\n    downloads {\n      id\n      state\n      size\n      live {\n        done\n      }\n    }\n  }\n": typeof types.TransfersDocument,
    "\n  mutation SignOut {\n    signOut\n  }\n": typeof types.SignOutDocument,
    "\n  query Search($query: String!) {\n    musicSearch(query: $query, limit: 5) {\n      artists {\n        id\n        name\n        cover\n        albumCount\n      }\n      albums {\n        id\n        name\n        artist\n        cover\n        year\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n    search(query: $query) {\n      titles {\n        ...Card\n      }\n      videos {\n        id\n        label\n        name\n        title {\n          name\n        }\n      }\n    }\n  }\n": typeof types.SearchDocument,
    "\n  query RecentTitles($ids: [Int!]!) {\n    titles(ids: $ids) {\n      id\n    }\n  }\n": typeof types.RecentTitlesDocument,
    "\n  query DownloadStates {\n    downloads {\n      id\n      state\n    }\n  }\n": typeof types.DownloadStatesDocument,
    "\n  mutation PauseDownloads($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n": typeof types.PauseDownloadsDocument,
    "\n  mutation ResumeDownloads($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n": typeof types.ResumeDownloadsDocument,
    "\n  query Releases($seriesId: Int!, $season: Int!, $episodes: [Int!]!, $query: String) {\n    series(id: $seriesId) {\n      releases(season: $season, episodes: $episodes, query: $query) {\n        ...ReleaseCandidateFields\n      }\n    }\n  }\n": typeof types.ReleasesDocument,
    "\n  mutation GrabRelease($release: ReleaseInput!, $seriesId: Int, $episodes: [EpisodeNumberInput!]!) {\n    grabRelease(release: $release, seriesId: $seriesId, episodes: $episodes) {\n      id\n    }\n  }\n": typeof types.GrabReleaseDocument,
    "\n  mutation DeleteDownloaded($seriesId: Int!, $season: Int) {\n    deleteDownloaded(seriesId: $seriesId, season: $season) {\n      undone\n      problems\n    }\n  }\n": typeof types.DeleteDownloadedDocument,
    "\n  mutation LookForAgain($seriesId: Int!, $season: Int, $episode: Int) {\n    lookForAgain(seriesId: $seriesId, season: $season, episode: $episode)\n  }\n": typeof types.LookForAgainDocument,
    "\n  query Libraries {\n    libraries {\n      name\n      kind\n      showCount\n      movieCount\n      albumCount\n      trackCount\n      bookCount\n    }\n  }\n": typeof types.LibrariesDocument,
    "\n  query Settings {\n    settings {\n      ...SettingsFields\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": typeof types.SettingsDocument,
    "\n  fragment SchemeFields on ColorScheme {\n    id\n    name\n    builtIn\n    published\n    editable\n    code\n    shareCode\n    forkedFrom {\n      id\n      name\n    }\n    palette {\n      seeds {\n        name\n        value\n      }\n      overrides {\n        name\n        value\n      }\n      tokens {\n        name\n        value\n      }\n      warnings {\n        foreground\n        background\n        ratio\n        minimum\n      }\n    }\n  }\n": typeof types.SchemeFieldsFragmentDoc,
    "\n  query Appearance {\n    appearance {\n      mode\n      style\n      mediaTint\n      light {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n      dark {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n    }\n  }\n": typeof types.AppearanceDocument,
    "\n  query Clip($id: Int!) {\n    clip(id: $id) {\n      ...ClipFields\n    }\n  }\n": typeof types.ClipDocument,
    "\n  query RenderingClips {\n    clips(scope: RENDERING) {\n      ...ClipFields\n    }\n  }\n": typeof types.RenderingClipsDocument,
    "\n  query Status {\n    server {\n      setupRequired\n      clips\n      subtitles\n      downloads\n      sources\n      smtp\n      email\n      publicUrl\n    }\n    viewer {\n      ...Viewer\n    }\n  }\n": typeof types.StatusDocument,
    "\n  query People {\n    users {\n      ...Person\n    }\n  }\n": typeof types.PeopleDocument,
    "\n  fragment InboxFields on Inbox {\n    items {\n      ...NotificationFields\n    }\n    unread\n  }\n": typeof types.InboxFieldsFragmentDoc,
    "\n  query Inbox {\n    notifications {\n      ...InboxFields\n    }\n  }\n": typeof types.InboxDocument,
    "\n  mutation MarkNotificationsRead($ids: [Int!]) {\n    markNotificationsRead(ids: $ids) {\n      ...InboxFields\n    }\n  }\n": typeof types.MarkNotificationsReadDocument,
    "\n  mutation DeleteNotifications($id: Int) {\n    deleteNotifications(id: $id) {\n      ...InboxFields\n    }\n  }\n": typeof types.DeleteNotificationsDocument,
    "\n  query LibraryAlbums($library: String!, $sort: AlbumSort!) {\n    albums(library: $library, sort: $sort, limit: 5000) {\n      ...AlbumCard\n    }\n  }\n": typeof types.LibraryAlbumsDocument,
    "\n  query LibraryArtists($library: String!) {\n    artists(library: $library) {\n      ...ArtistCard\n    }\n  }\n": typeof types.LibraryArtistsDocument,
    "\n  query LibrarySongs($library: String!, $query: String!) {\n    songs(library: $library, query: $query, limit: 300) {\n      ...MusicTrack\n    }\n  }\n": typeof types.LibrarySongsDocument,
    "\n  query Playlists {\n    playlists {\n      ...PlaylistCard\n    }\n  }\n": typeof types.PlaylistsDocument,
    "\n  query PlayQueue {\n    playQueue {\n      tracks {\n        ...MusicTrack\n      }\n      current\n      position\n      shuffled\n      repeat\n      changedBy\n      updatedAt\n    }\n  }\n": typeof types.PlayQueueDocument,
    "\n  query Track($id: Int!) {\n    track(id: $id) {\n      ...MusicTrack\n    }\n  }\n": typeof types.TrackDocument,
    "\n  mutation SavePlayQueue($input: QueueInput!) {\n    savePlayQueue(input: $input) {\n      updatedAt\n    }\n  }\n": typeof types.SavePlayQueueDocument,
    "\n  mutation MeasureLoudness($trackId: Int!) {\n    measureLoudness(trackId: $trackId) {\n      ...MusicTrack\n    }\n  }\n": typeof types.MeasureLoudnessDocument,
    "\n  mutation Played($trackId: Int!) {\n    played(trackId: $trackId)\n  }\n": typeof types.PlayedDocument,
    "\n  mutation NowPlaying($trackId: Int, $position: Float!, $paused: Boolean!) {\n    nowPlaying(trackId: $trackId, position: $position, paused: $paused)\n  }\n": typeof types.NowPlayingDocument,
    "\n  mutation Star($kind: MusicKind!, $id: Int!, $starred: Boolean!) {\n    star(kind: $kind, id: $id, starred: $starred)\n  }\n": typeof types.StarDocument,
    "\n  query Lyrics($trackId: Int!) {\n    lyrics(trackId: $trackId) {\n      synced\n      source\n      lines {\n        start\n        text\n      }\n    }\n  }\n": typeof types.LyricsDocument,
    "\n  query SimilarTracks($trackId: Int!, $exclude: [Int!]!) {\n    similarTracks(trackId: $trackId, count: 25, exclude: $exclude) {\n      ...MusicTrack\n    }\n  }\n": typeof types.SimilarTracksDocument,
    "\n  query AlbumTracks($id: Int!) {\n    album(id: $id) {\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": typeof types.AlbumTracksDocument,
    "\n  query PlaylistNames {\n    playlists {\n      id\n      name\n      mine\n    }\n  }\n": typeof types.PlaylistNamesDocument,
    "\n  mutation AddToPlaylist($id: Int!, $tracks: [Int!]!) {\n    addToPlaylist(id: $id, tracks: $tracks) {\n      id\n      name\n    }\n  }\n": typeof types.AddToPlaylistDocument,
    "\n  mutation CreatePlaylist($name: String!, $tracks: [Int!]!) {\n    createPlaylist(name: $name, tracks: $tracks) {\n      id\n      name\n    }\n  }\n": typeof types.CreatePlaylistDocument,
    "\n  mutation StartListenRoom($input: NewListenRoom!) {\n    startListenRoom(input: $input) {\n      code\n    }\n  }\n": typeof types.StartListenRoomDocument,
    "\n  query ClipAllowance {\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n": typeof types.ClipAllowanceDocument,
    "\n  mutation UpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n": typeof types.UpdateClipDocument,
    "\n  mutation ShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n": typeof types.ShareClipDocument,
    "\n  mutation CreateClip($input: NewClip!) {\n    createClip(input: $input) {\n      ...ClipFields\n    }\n  }\n": typeof types.CreateClipDocument,
    "\n  query Playback($id: Int!) {\n    video(id: $id) {\n      ...Playback\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": typeof types.PlaybackDocument,
    "\n  query RoomPlayback($code: String!, $id: Int!) {\n    room(code: $code) {\n      video(id: $id) {\n        ...Playback\n      }\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": typeof types.RoomPlaybackDocument,
    "\n  mutation SaveProgress($videoId: Int!, $position: Float!, $duration: Float!) {\n    saveProgress(videoId: $videoId, position: $position, duration: $duration) {\n      id\n    }\n  }\n": typeof types.SaveProgressDocument,
    "\n  mutation TakeScreenshot($input: NewScreenshot!) {\n    takeScreenshot(input: $input) {\n      ...ClipFields\n    }\n  }\n": typeof types.TakeScreenshotDocument,
    "\n  mutation StartRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n": typeof types.StartRoomDocument,
    "\n  query PlayerSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n": typeof types.PlayerScheduleDocument,
    "\n  query PlayerOverview($id: Int!, $videoId: Int!) {\n    title(id: $id) {\n      overview\n    }\n    video(id: $videoId) {\n      overview\n    }\n  }\n": typeof types.PlayerOverviewDocument,
    "\n  query Room($code: String!) {\n    room(code: $code) {\n      code\n      signedIn\n      isHost\n      canShare\n      canInvite\n      title {\n        id\n        name\n        backdrop\n      }\n    }\n  }\n": typeof types.RoomDocument,
    "\n  subscription Events {\n    events {\n      __typename\n      ... on ConfigChanged {\n        error\n      }\n      ... on ScanFinished {\n        library\n      }\n      ... on LibraryChanged {\n        library\n      }\n      ... on MetadataChanged {\n        titleId\n        status\n      }\n      ... on ListChanged {\n        list\n      }\n      ... on SeriesChanged {\n        seriesId\n      }\n      ... on EpisodesImported {\n        library\n      }\n      ... on NotificationReceived {\n        notification {\n          ...NotificationFields\n        }\n      }\n      ... on ClipChanged {\n        clipId\n        state\n        progress\n      }\n      ... on QueueChanged {\n        by\n      }\n      ... on PlaybackChanged {\n        client\n        trackId\n        position\n        paused\n      }\n      ... on ExtensionViewChanged {\n        extension\n      }\n    }\n  }\n": typeof types.EventsDocument,
    "\n  query Album($id: Int!) {\n    album(id: $id) {\n      ...AlbumCard\n      coverTint\n      library\n      releaseDate\n      originalDate\n      genres\n      releaseTypes\n      labels\n      discTitles {\n        disc\n        title\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": typeof types.AlbumDocument,
    "\n  query MoreByArtist($id: Int!) {\n    artist(id: $id) {\n      albums {\n        ...AlbumCard\n      }\n    }\n  }\n": typeof types.MoreByArtistDocument,
    "\n  query Artist($id: Int!) {\n    artist(id: $id) {\n      ...ArtistCard\n      coverTint\n      albums {\n        ...AlbumCard\n        releaseTypes\n      }\n      appearsOn {\n        ...AlbumCard\n      }\n      topTracks(count: 200) {\n        ...MusicTrack\n      }\n    }\n  }\n": typeof types.ArtistDocument,
    "\n  query Calendar($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n": typeof types.CalendarDocument,
    "\n  query Clips($scope: ClipScope!, $kind: ClipKind, $book: Int) {\n    clips(scope: $scope, kind: $kind, book: $book) {\n      ...ClipFields\n    }\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n": typeof types.ClipsDocument,
    "\n  mutation RenderClip($id: Int!) {\n    renderClip(id: $id) {\n      ...ClipFields\n    }\n  }\n": typeof types.RenderClipDocument,
    "\n  mutation ClipsUpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n": typeof types.ClipsUpdateClipDocument,
    "\n  mutation ClipsShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n": typeof types.ClipsShareClipDocument,
    "\n  mutation UnshareClip($id: Int!, $userId: Int!) {\n    unshareClip(id: $id, userId: $userId) {\n      ...ClipFields\n    }\n  }\n": typeof types.UnshareClipDocument,
    "\n  mutation DeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n": typeof types.DeleteClipDocument,
    "\n  mutation HideClip($id: Int!) {\n    hideClip(id: $id)\n  }\n": typeof types.HideClipDocument,
    "\n  query AddMedia($query: String, $kind: AddMediaKind, $source: String) {\n    addMedia(query: $query, kind: $kind, source: $source) {\n      hasSources\n      sources\n      errors\n      libraries {\n        name\n        kind\n        managed\n      }\n      recommendations {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      shows {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      movies {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      books {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      music {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n    }\n  }\n": typeof types.AddMediaDocument,
    "\n  query Downloads {\n    downloads {\n      ...DownloadFields\n    }\n  }\n": typeof types.DownloadsDocument,
    "\n  query Engine {\n    downloadEngine {\n      ...EngineFields\n    }\n  }\n": typeof types.EngineDocument,
    "\n  mutation DownloadsPause($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n": typeof types.DownloadsPauseDocument,
    "\n  mutation DownloadsResume($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n": typeof types.DownloadsResumeDocument,
    "\n  mutation DownloadsRecheck($ids: [Int!]!) {\n    recheckDownloads(ids: $ids) {\n      id\n    }\n  }\n": typeof types.DownloadsRecheckDocument,
    "\n  mutation ImportDownload($id: Int!) {\n    importDownload(id: $id) {\n      id\n    }\n  }\n": typeof types.ImportDownloadDocument,
    "\n  mutation RemoveDownloads($ids: [Int!]!, $deleteFiles: Boolean!) {\n    removeDownloads(ids: $ids, deleteFiles: $deleteFiles)\n  }\n": typeof types.RemoveDownloadsDocument,
    "\n  query Home {\n    home {\n      continueWatching {\n        position\n        upNext\n        newEpisode\n        watchedAt\n        video {\n          id\n          label\n          name\n          still\n          duration\n          title {\n            id\n            name\n            poster\n            backdrop\n            posterTint\n            backdropTint\n          }\n        }\n      }\n      recentlyAdded {\n        library\n        titles {\n          ...Card\n        }\n      }\n      popularHere {\n        people\n        title {\n          ...Card\n        }\n      }\n    }\n  }\n": typeof types.HomeDocument,
    "\n  query ComingUp($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n": typeof types.ComingUpDocument,
    "\n  query MusicHome {\n    musicHome {\n      recentlyPlayed {\n        ...AlbumCard\n      }\n      recentlyAdded {\n        ...AlbumCard\n      }\n    }\n  }\n": typeof types.MusicHomeDocument,
    "\n  query Invite($token: String!) {\n    invite(token: $token) {\n      expiresAt\n      libraries\n    }\n  }\n": typeof types.InviteDocument,
    "\n  mutation AcceptInvite($token: String!, $username: String!, $password: String!) {\n    acceptInvite(token: $token, username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": typeof types.AcceptInviteDocument,
    "\n  query Library($name: String!) {\n    library(name: $name) {\n      titles {\n        ...Card\n      }\n    }\n  }\n": typeof types.LibraryDocument,
    "\n  query AccountLink($code: String!) {\n    accountLink(code: $code) {\n      extensionName\n      identity\n      can\n    }\n  }\n": typeof types.AccountLinkDocument,
    "\n  mutation ConfirmAccountLink($code: String!) {\n    confirmAccountLink(code: $code) {\n      extension\n    }\n  }\n": typeof types.ConfirmAccountLinkDocument,
    "\n  query ListenRoom($code: String!) {\n    listenRoom(code: $code) {\n      code\n      hostName\n      signedIn\n      isHost\n      canShare\n      canInvite\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": typeof types.ListenRoomDocument,
    "\n  query Playlist($id: Int!) {\n    playlist(id: $id) {\n      ...PlaylistCard\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": typeof types.PlaylistDocument,
    "\n  mutation UpdatePlaylist($id: Int!, $input: PlaylistInput!) {\n    updatePlaylist(id: $id, input: $input) {\n      id\n    }\n  }\n": typeof types.UpdatePlaylistDocument,
    "\n  mutation DeletePlaylist($id: Int!) {\n    deletePlaylist(id: $id)\n  }\n": typeof types.DeletePlaylistDocument,
    "\n  query Requests {\n    requests {\n      id\n      user {\n        ...Person\n      }\n      name\n      kind\n      year\n      poster\n      library\n      state\n      title {\n        id\n      }\n      note\n      createdAt\n      have\n      aired\n    }\n  }\n": typeof types.RequestsDocument,
    "\n  mutation ApproveRequest($id: Int!) {\n    approveRequest(id: $id) {\n      id\n    }\n  }\n": typeof types.ApproveRequestDocument,
    "\n  mutation DeclineRequest($id: Int!) {\n    declineRequest(id: $id) {\n      id\n    }\n  }\n": typeof types.DeclineRequestDocument,
    "\n  mutation DeleteRequest($id: Int!) {\n    deleteRequest(id: $id)\n  }\n": typeof types.DeleteRequestDocument,
    "\n  query PasswordReset($token: String!) {\n    passwordReset(token: $token)\n  }\n": typeof types.PasswordResetDocument,
    "\n  mutation RequestPasswordReset($who: String!) {\n    requestPasswordReset(who: $who)\n  }\n": typeof types.RequestPasswordResetDocument,
    "\n  mutation ResetPassword($token: String!, $password: String!) {\n    resetPassword(token: $token, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": typeof types.ResetPasswordDocument,
    "\n  mutation Scan($library: String) {\n    scan(library: $library)\n  }\n": typeof types.ScanDocument,
    "\n  mutation AddLibrary($input: LibraryInput!) {\n    addLibrary(input: $input) {\n      raw\n    }\n  }\n": typeof types.AddLibraryDocument,
    "\n  mutation UpdateLibrary($name: String!, $input: LibraryInput!) {\n    updateLibrary(name: $name, input: $input) {\n      raw\n    }\n  }\n": typeof types.UpdateLibraryDocument,
    "\n  mutation RemoveLibrary($name: String!) {\n    removeLibrary(name: $name) {\n      raw\n    }\n  }\n": typeof types.RemoveLibraryDocument,
    "\n  query Folders($path: String) {\n    folders(path: $path) {\n      path\n      parent\n      home\n      folders {\n        name\n        path\n      }\n    }\n  }\n": typeof types.FoldersDocument,
    "\n  mutation SaveServer($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n": typeof types.SaveServerDocument,
    "\n  query Passkeys {\n    viewer {\n      passkeys {\n        id\n        name\n        createdAt\n        lastUsed\n      }\n    }\n  }\n": typeof types.PasskeysDocument,
    "\n  mutation StartPasskeyRegistration($name: String) {\n    startPasskeyRegistration(name: $name) {\n      challenge\n      options\n    }\n  }\n": typeof types.StartPasskeyRegistrationDocument,
    "\n  mutation FinishPasskeyRegistration($challenge: String!, $credential: JSON!) {\n    finishPasskeyRegistration(challenge: $challenge, credential: $credential) {\n      id\n    }\n  }\n": typeof types.FinishPasskeyRegistrationDocument,
    "\n  mutation DeletePasskey($id: Int!) {\n    deletePasskey(id: $id) {\n      id\n    }\n  }\n": typeof types.DeletePasskeyDocument,
    "\n  query LinkedAccounts {\n    linkedAccounts {\n      extension\n      extensionName\n      identity\n      linkedAt\n    }\n  }\n": typeof types.LinkedAccountsDocument,
    "\n  mutation UnlinkAccount($extension: String!) {\n    unlinkAccount(extension: $extension)\n  }\n": typeof types.UnlinkAccountDocument,
    "\n  mutation ChangePassword($current: String!, $new: String!) {\n    changePassword(current: $current, new: $new)\n  }\n": typeof types.ChangePasswordDocument,
    "\n  query MyEmail {\n    viewer {\n      email\n    }\n  }\n": typeof types.MyEmailDocument,
    "\n  mutation SetEmail($email: String, $password: String!) {\n    setEmail(email: $email, password: $password)\n  }\n": typeof types.SetEmailDocument,
    "\n  mutation SendTestEmail($to: String!) {\n    sendTestEmail(to: $to)\n  }\n": typeof types.SendTestEmailDocument,
    "\n  mutation ReplaceConfig($text: String!) {\n    replaceConfig(text: $text) {\n      raw\n    }\n  }\n": typeof types.ReplaceConfigDocument,
    "\n  query SkippedFiles {\n    skippedFiles {\n      library\n      path\n      reason\n    }\n  }\n": typeof types.SkippedFilesDocument,
    "\n  query Title($id: Int!) {\n    title(id: $id) {\n      ...TitleDetail\n    }\n  }\n": typeof types.TitleDocument,
    "\n  query Similar($id: Int!) {\n    title(id: $id) {\n      similar {\n        recommendations {\n          ...DiscoverResultFields\n        }\n        alsoWatched {\n          ...Card\n        }\n      }\n    }\n  }\n": typeof types.SimilarDocument,
    "\n  query MatchCandidates($id: Int!, $query: String, $provider: Provider) {\n    title(id: $id) {\n      matchCandidates(query: $query, provider: $provider) {\n        query\n        results {\n          provider\n          id\n          name\n          year\n          poster\n          overview\n        }\n      }\n    }\n  }\n": typeof types.MatchCandidatesDocument,
    "\n  query TitleDownloads {\n    downloads {\n      id\n      state\n      seriesId\n      episodes {\n        season\n        episode\n      }\n      live {\n        stage\n        progress\n        downloadRate\n        eta\n      }\n    }\n  }\n": typeof types.TitleDownloadsDocument,
    "\n  mutation SetWatched($videoIds: [Int!]!, $watched: Boolean!) {\n    setWatched(videoIds: $videoIds, watched: $watched) {\n      id\n    }\n  }\n": typeof types.SetWatchedDocument,
    "\n  mutation SetTitleWatched($id: Int!, $watched: Boolean!) {\n    setTitleWatched(id: $id, watched: $watched) {\n      id\n    }\n  }\n": typeof types.SetTitleWatchedDocument,
    "\n  mutation RefreshTitle($id: Int!) {\n    refreshTitle(id: $id) {\n      id\n    }\n  }\n": typeof types.RefreshTitleDocument,
    "\n  mutation StartTitleRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n": typeof types.StartTitleRoomDocument,
    "\n  mutation MatchTitle($id: Int!, $provider: Provider!, $providerId: String!) {\n    matchTitle(id: $id, provider: $provider, providerId: $providerId) {\n      id\n    }\n  }\n": typeof types.MatchTitleDocument,
    "\n  query SearchSubtitles($videoId: Int!, $languages: [String!], $query: String) {\n    searchSubtitles(videoId: $videoId, languages: $languages, query: $query) {\n      fileId\n      fileName\n      language\n      release\n      fps\n      downloadCount\n      hearingImpaired\n      foreignPartsOnly\n      aiTranslated\n      machineTranslated\n      fromTrusted\n      moviehashMatch\n      uploader\n    }\n  }\n": typeof types.SearchSubtitlesDocument,
    "\n  mutation DownloadSubtitle($input: DownloadSubtitleInput!) {\n    downloadSubtitle(input: $input) {\n      filename\n      remaining\n      resetTime\n    }\n  }\n": typeof types.DownloadSubtitleDocument,
    "\n  query Wanted {\n    wanted {\n      seriesId\n      title {\n        id\n        poster\n        backdrop\n      }\n      show\n      season\n      episode\n      name\n      airAt\n      aired\n      state\n      attempts\n      searchedAt\n      nextSearch\n    }\n  }\n": typeof types.WantedDocument,
};
const documents: Documents = {
    "fragment Person on User {\n  id\n  username\n  avatar\n}\n\nfragment PermissionsFields on Permissions {\n  allLibraries\n  libraries\n  request\n  autoApprove\n  requestLimit\n  manageRequests\n  manageShows\n  downloads\n  editMetadata\n  watchTogether\n  shareLinks\n  clip\n  clipMaxLength\n  clipLimit\n  clipStorage\n  clipLinks\n  offlineDownloads\n  invite\n  inviteLimit\n  manageExtensions\n}\n\nfragment Viewer on User {\n  ...Person\n  isAdmin\n  permissions {\n    ...PermissionsFields\n  }\n}\n\nfragment Card on Title {\n  id\n  kind\n  library\n  name\n  year\n  poster\n  backdrop\n  watchedCount\n  videoCount\n  progress\n  freshCount\n}\n\nfragment VideoRow on Video {\n  id\n  season\n  episode\n  episodeEnd\n  label\n  name\n  overview\n  still\n  customStill\n  airDate\n  duration\n  position\n  finished\n}\n\nfragment TitleDetail on Title {\n  ...Card\n  posterTint\n  backdropTint\n  customPoster\n  customBackdrop\n  overview\n  genres\n  rating\n  path\n  matchState\n  provider\n  providerId\n  libraryProvider\n  seasons {\n    number\n    name\n    title\n    overview\n    poster\n    episodes {\n      ...VideoRow\n    }\n  }\n  movie {\n    ...VideoRow\n  }\n  nextUp {\n    resuming\n    video {\n      ...VideoRow\n    }\n  }\n}\n\nfragment Playback on Video {\n  id\n  still\n  label\n  name\n  position\n  finished\n  title {\n    id\n    kind\n    name\n    backdrop\n  }\n  previous {\n    id\n    label\n    name\n  }\n  next {\n    id\n    still\n    label\n    name\n  }\n  media {\n    duration\n    video {\n      index\n      codec\n      codecString\n      width\n      height\n      fps\n      bitDepth\n      hdr\n    }\n    audio {\n      index\n      codec\n      codecString\n      channels\n      language\n      title\n      default\n    }\n    subtitles {\n      id\n      codec\n      language\n      title\n      default\n      forced\n      supported\n      image\n    }\n    fonts {\n      index\n      filename\n    }\n    chapters {\n      start\n      end\n      title\n    }\n  }\n}\n\nfragment TranscodingFields on Transcoding {\n  vaapi\n  vaapiError\n  nvenc\n  nvencError\n  softwareH264\n}\n\nfragment DiscoverResultFields on DiscoverResult {\n  category\n  provider\n  id\n  name\n  romaji\n  year\n  poster\n  overview\n  library\n  titleId\n  seriesId\n  monitor\n  requestState\n  because\n}\n\nfragment ClipFields on Clip {\n  id\n  kind\n  screenshot\n  name\n  mine\n  canManage\n  owner {\n    ...Person\n  }\n  source {\n    video {\n      id\n    }\n    title {\n      id\n    }\n    book {\n      id\n      title\n      cover\n      coverTint\n    }\n    name\n    kind\n    label\n    year\n    status\n  }\n  quote {\n    text\n    author\n  }\n  start\n  end\n  audio\n  subtitles\n  quality {\n    height\n    halfRate\n  }\n  state\n  progress\n  error\n  bytes\n  width\n  height\n  fps\n  renderedAt\n  createdAt\n  sharedAt\n  public\n  link\n  linkLive\n  recipients {\n    user {\n      ...Person\n    }\n    sharedAt\n    hidden\n  }\n  file\n  poster\n}\n\nfragment ClipAllowanceFields on ClipAllowance {\n  canClip\n  canLink\n  maxLength\n  bytes\n  rendered\n  storage\n  limit\n  customDefaultFont\n}\n\nfragment NotificationFields on Notification {\n  id\n  kind\n  priority\n  title\n  body\n  image\n  link\n  actor {\n    ...Person\n  }\n  createdAt\n  expiresAt\n  readAt\n}\n\nfragment DownloadFields on Download {\n  category\n  id\n  name\n  seriesId\n  seriesName\n  title {\n    id\n  }\n  poster\n  episodes {\n    season\n    episode\n  }\n  source\n  size\n  savePath\n  state\n  importState\n  importError\n  importMode\n  error\n  addedAt\n  finishedAt\n  importedAt\n  requestedBy {\n    username\n  }\n  live {\n    stage\n    paused\n    progress\n    downloadRate\n    uploadRate\n    done\n    uploaded\n    ratio\n    peers\n    seeds\n    seedingSeconds\n    eta\n    pieces\n  }\n  seedGoal {\n    ratio\n    seconds\n  }\n}\n\nfragment EngineFields on DownloadEngine {\n  version\n  downloadRate\n  uploadRate\n  active\n  killSwitch\n  listening\n  listenError\n  slowHours\n  downloadPath\n}\n\nfragment SeriesEpisodeFields on SeriesEpisode {\n  season\n  episode\n  absolute\n  name\n  airAt\n  aired\n  state\n  attempts\n  searchedAt\n  nextSearch\n  downloadId\n  video {\n    id\n  }\n}\n\nfragment SeedingFields on Seeding {\n  ratio\n  time\n  idle\n  then\n}\n\nfragment SeriesFields on Series {\n  id\n  monitor\n  status\n  next {\n    ...SeriesEpisodeFields\n  }\n  title {\n    id\n  }\n  library\n  managed\n  path\n  name\n  year\n  poster\n  overview\n  provider\n  providerId\n  profile\n  effectiveProfile\n  sources\n  groups\n  aliases\n  knownAs\n  numbering\n  naming\n  style {\n    file\n    folder\n    agreement\n    samples\n  }\n  seeding {\n    ...SeedingFields\n  }\n  scheduleAt\n  addedAt\n  counts {\n    have\n    wanted\n    missing\n    grabbed\n    total\n    upcoming\n    skipped\n  }\n  episodes {\n    ...SeriesEpisodeFields\n  }\n}\n\nfragment ReleaseCandidateFields on ReleaseCandidate {\n  release {\n    title\n    source\n    link\n    infoHash\n    size\n    seeders\n    leechers\n    published\n    page\n  }\n  attributes {\n    group\n    resolution\n    codec\n    source\n    dualAudio\n    version\n    proper\n    tenBit\n  }\n  episodes {\n    season\n    episode\n  }\n  batch\n  verdict {\n    accepted\n    score\n    rejections\n    warnings\n    nonstandard\n  }\n}\n\nfragment CalendarEntryFields on CalendarEntry {\n  seriesId\n  title {\n    id\n  }\n  library\n  show\n  poster\n  backdrop\n  backdropTint\n  monitor\n  season\n  episode\n  absolute\n  name\n  airAt\n  state\n  video {\n    id\n  }\n  download {\n    stage\n    progress\n    downloadRate\n    eta\n  }\n}\n\nfragment SettingsFields on Settings {\n  network {\n    host\n    port\n    cors\n    trustedProxies\n    publicUrl\n  }\n  log {\n    level\n  }\n  scan {\n    watch\n    interval\n  }\n  metadata {\n    tmdbApiKey\n    language\n  }\n  subtitles {\n    apiKey\n    username\n    password\n    languages\n    autoDownload\n  }\n  transcode {\n    hardware\n    vaapiDevice\n    cudaDevice\n  }\n  clips {\n    enabled\n    path\n    publicLinks\n    concurrency\n    maxStorage\n    fontsDir\n    defaultFont\n  }\n  music {\n    onlineLyrics\n    lyricsUrl\n    analyzeLoudness\n  }\n  downloads {\n    path\n    import\n    port\n    upnp\n    dht\n    maxActive\n    downloadLimit\n    uploadLimit\n    slowDownloadLimit\n    slowUploadLimit\n    slowFrom\n    slowTo\n    bindInterface\n    proxy\n    seeding {\n      ...SeedingFields\n    }\n  }\n  automation {\n    defaultMonitor\n    rssInterval\n    retry {\n      every\n      until\n    }\n    renameSuggestions\n  }\n  requests {\n    monitor\n  }\n  signIn {\n    style\n    publicProfiles\n  }\n  smtp {\n    host\n    port\n    security\n    username\n    password\n    from\n  }\n  tailscale {\n    detect\n    socket\n    expose\n    httpsPort\n  }\n  tailscaleStatus {\n    state\n    dnsName\n    ips\n    https\n    funnel\n    url\n    warning\n    serveError\n  }\n  publicUrl\n  sources {\n    name\n    kind\n    url\n    feed\n    apiKey\n    categories\n    enabled\n    downloadPath\n    seeding {\n      ...SeedingFields\n    }\n  }\n  profiles {\n    name\n    resolutions\n    groups\n    require\n    reject\n    minSize\n    maxSize\n    codecs\n    preferDualAudio\n    batches\n    minSeeders\n  }\n  libraries {\n    name\n    path\n    kind\n    metadataProvider\n    managed\n    profile\n    downloadPath\n    resolvedPath\n    exists\n    error\n    titleCount\n    skippedCount\n  }\n  raw\n  error\n  paths {\n    config\n    data\n    log\n  }\n}\n\nfragment MusicTrack on Track {\n  id\n  title\n  artist\n  artists {\n    id\n    name\n  }\n  album\n  albumId\n  albumArtist\n  library\n  disc\n  number\n  year\n  duration\n  codec\n  suffix\n  lossless\n  bitrate\n  sampleRate\n  bitDepth\n  channels\n  size\n  file\n  flac\n  cover\n  coverTint\n  gains {\n    trackGain\n    trackPeak\n    albumGain\n    albumPeak\n    pending\n  }\n  starred\n  rating\n  playCount\n}\n\nfragment AlbumCard on Album {\n  id\n  name\n  artist\n  artists {\n    id\n    name\n  }\n  year\n  cover\n  trackCount\n  duration\n  compilation\n  starred\n  playCount\n  addedAt\n}\n\nfragment ArtistCard on Artist {\n  id\n  name\n  albumCount\n  trackCount\n  cover\n  starred\n}\n\nfragment PlaylistCard on Playlist {\n  id\n  name\n  comment\n  public\n  mine\n  trackCount\n  duration\n  covers\n  owner {\n    id\n    username\n  }\n}\n\nfragment BookCard on Book {\n  id\n  library\n  title\n  authors\n  series\n  seriesIndex\n  year\n  cover\n  length\n  addedAt\n  reading {\n    position\n    progress\n    finished\n    updatedAt\n  }\n}\n\nfragment BookDetail on Book {\n  ...BookCard\n  description\n  publisher\n  published\n  language\n  isbn\n  genres\n  format\n  chapterCount\n  pages\n  rating\n  size\n  provider\n  providerUrl\n  fetched\n  coverTint\n  content\n  files\n  file\n}\n\nfragment QuoteMark on Clip {\n  id\n  name\n  mine\n  canManage\n  public\n  link\n  linkLive\n  createdAt\n  sharedAt\n  owner {\n    ...Person\n  }\n  source {\n    label\n  }\n  quote {\n    text\n    range {\n      start\n      end\n    }\n  }\n  recipients {\n    user {\n      ...Person\n    }\n  }\n}\n\nfragment ExtensionField on FormField {\n  name\n  label\n  help\n  kind\n  range {\n    min\n    max\n    integer\n  }\n  choices {\n    value\n    label\n  }\n  each {\n    kind\n    range {\n      min\n      max\n      integer\n    }\n    choices {\n      value\n      label\n    }\n  }\n  libraries\n  default\n  required\n}\n\nfragment ExtensionViewFields on ExtensionView {\n  extension\n  extensionName\n  nodes {\n    id\n    parent\n    component {\n      __typename\n      ... on ViewSection {\n        title\n        description\n      }\n      ... on ViewList {\n        rows\n      }\n      ... on ViewRow {\n        label\n        detail\n      }\n      ... on ViewText {\n        text\n      }\n      ... on ViewNotice {\n        level\n        text\n      }\n      ... on ViewButton {\n        label\n        action\n        style\n      }\n      ... on ViewInput {\n        value\n        field {\n          ...ExtensionField\n        }\n      }\n    }\n  }\n}\n\nfragment ExtensionSigningFields on ExtensionSigning {\n  author\n  maintainers\n  pinned\n  pinnedAt\n}\n\nfragment InstalledExtensionFields on InstalledExtension {\n  id\n  name\n  version\n  description\n  authors\n  license\n  status\n  problem\n  enabled\n  signing {\n    ...ExtensionSigningFields\n  }\n  capabilities\n  hasSettings\n  installedAt\n  updatedAt\n}\n\nfragment ExtensionPackageFields on ExtensionPackage {\n  token\n  id\n  name\n  version\n  description\n  authors\n  license\n  signing {\n    ...ExtensionSigningFields\n  }\n  installedVersion\n  asks\n  keyChanged\n}": types.PersonFragmentDoc,
    "\n  query Books($library: String!) {\n    books(library: $library) {\n      ...BookCard\n    }\n  }\n": types.BooksDocument,
    "\n  query Book($id: Int!) {\n    book(id: $id) {\n      ...BookDetail\n    }\n  }\n": types.BookDocument,
    "\n  query ReadingNow {\n    readingNow {\n      ...BookCard\n    }\n    newBooks(limit: 18) {\n      library\n      books {\n        ...BookCard\n      }\n    }\n  }\n": types.ReadingNowDocument,
    "\n  mutation SaveReading($id: Int!, $position: Int!, $at: Int!) {\n    saveReading(id: $id, position: $position, at: $at) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n": types.SaveReadingDocument,
    "\n  mutation SetBookFinished($id: Int!, $finished: Boolean!) {\n    setBookFinished(id: $id, finished: $finished) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n": types.SetBookFinishedDocument,
    "\n  mutation RefreshBook($id: Int!) {\n    refreshBook(id: $id) {\n      id\n    }\n  }\n": types.RefreshBookDocument,
    "\n  query BookQuotes($id: Int!) {\n    book(id: $id) {\n      id\n      quotes {\n        ...QuoteMark\n      }\n    }\n  }\n": types.BookQuotesDocument,
    "\n  mutation CreateQuote($input: NewQuote!) {\n    createQuote(input: $input) {\n      ...QuoteMark\n    }\n  }\n": types.CreateQuoteDocument,
    "\n  mutation UpdateQuote($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      id\n    }\n  }\n": types.UpdateQuoteDocument,
    "\n  mutation ShareQuote($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      id\n    }\n  }\n": types.ShareQuoteDocument,
    "\n  mutation DeleteQuote($id: Int!) {\n    deleteClip(id: $id)\n  }\n": types.DeleteQuoteDocument,
    "\n  mutation HideQuote($id: Int!) {\n    hideClip(id: $id)\n  }\n": types.HideQuoteDocument,
    "\n  mutation AddMediaDownload($input: AddMediaDownloadInput!) {\n    addMediaDownload(input: $input) {\n      id\n      name\n    }\n  }\n": types.AddMediaDownloadDocument,
    "\n  query ColorSchemes {\n    colorSchemes {\n      ...SchemeFields\n    }\n  }\n": types.ColorSchemesDocument,
    "\n  query AppearanceSettings {\n    appearanceSettings {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n      mediaTint\n    }\n  }\n": types.AppearanceSettingsDocument,
    "\n  query ServerAppearance {\n    serverAppearance {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n    }\n  }\n": types.ServerAppearanceDocument,
    "\n  mutation SetAppearance($input: AppearanceSettingsInput!) {\n    setAppearance(input: $input) {\n      mode\n    }\n  }\n": types.SetAppearanceDocument,
    "\n  mutation SetServerAppearance($input: ServerAppearanceInput!) {\n    setServerAppearance(input: $input) {\n      style\n    }\n  }\n": types.SetServerAppearanceDocument,
    "\n  mutation SaveScheme($id: String, $input: SchemeInput!) {\n    saveScheme(id: $id, input: $input) {\n      ...SchemeFields\n    }\n  }\n": types.SaveSchemeDocument,
    "\n  mutation ForkScheme($id: String!) {\n    forkScheme(id: $id) {\n      ...SchemeFields\n    }\n  }\n": types.ForkSchemeDocument,
    "\n  mutation ImportScheme($code: String!, $name: String) {\n    importScheme(code: $code, name: $name) {\n      ...SchemeFields\n    }\n  }\n": types.ImportSchemeDocument,
    "\n  mutation DeleteScheme($id: String!) {\n    deleteScheme(id: $id)\n  }\n": types.DeleteSchemeDocument,
    "\n  mutation PublishScheme($id: String!, $published: Boolean!) {\n    publishScheme(id: $id, published: $published) {\n      id\n    }\n  }\n": types.PublishSchemeDocument,
    "\n  query DecodeScheme($code: String!) {\n    decodeScheme(code: $code) {\n      name\n      code\n      palette {\n        tokens {\n          name\n          value\n        }\n        warnings {\n          foreground\n          background\n          ratio\n          minimum\n        }\n      }\n    }\n  }\n": types.DecodeSchemeDocument,
    "\n  mutation SetTitleArtwork($id: Int!, $kind: TitleArtwork!, $image: Upload) {\n    setTitleArtwork(id: $id, kind: $kind, image: $image) {\n      id\n    }\n  }\n": types.SetTitleArtworkDocument,
    "\n  mutation SetVideoArtwork($videoId: Int!, $image: Upload) {\n    setVideoArtwork(videoId: $videoId, image: $image) {\n      id\n    }\n  }\n": types.SetVideoArtworkDocument,
    "\n  mutation SetAvatar($image: Upload!, $userId: Int) {\n    setAvatar(image: $image, userId: $userId) {\n      id\n      avatar\n    }\n  }\n": types.SetAvatarDocument,
    "\n  mutation RemoveAvatar($userId: Int) {\n    removeAvatar(userId: $userId) {\n      id\n      avatar\n    }\n  }\n": types.RemoveAvatarDocument,
    "\n  query ClipStorage {\n    clipStorage {\n      usage {\n        user {\n          ...Person\n        }\n        bytes\n        rendered\n        clips\n        storage\n        limit\n      }\n      publicClips {\n        ...ClipFields\n      }\n      bytes\n      dir\n    }\n  }\n": types.ClipStorageDocument,
    "\n  mutation SaveClipsConfig($clips: ClipsConfigInput!) {\n    updateSettings(patch: { clips: $clips }) {\n      clips {\n        enabled\n      }\n    }\n  }\n": types.SaveClipsConfigDocument,
    "\n  mutation DropClipRenders {\n    dropClipRenders\n  }\n": types.DropClipRendersDocument,
    "\n  mutation UnpublishClip($id: Int!) {\n    updateClip(id: $id, input: { public: false }) {\n      id\n    }\n  }\n": types.UnpublishClipDocument,
    "\n  mutation AdminDeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n": types.AdminDeleteClipDocument,
    "\n  mutation AddSeries($input: NewSeries!) {\n    addSeries(input: $input) {\n      id\n    }\n  }\n": types.AddSeriesDocument,
    "\n  query AiredEpisodes($provider: Provider!, $id: String!) {\n    airedEpisodes(provider: $provider, id: $id)\n  }\n": types.AiredEpisodesDocument,
    "\n  mutation CreateRequest($input: NewRequest!) {\n    createRequest(input: $input) {\n      id\n    }\n  }\n": types.CreateRequestDocument,
    "\n  mutation SaveSection($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n": types.SaveSectionDocument,
    "\n  query SettingsEngine {\n    downloadEngine {\n      downloadPath\n      killSwitch\n    }\n  }\n": types.SettingsEngineDocument,
    "\n  mutation AddSource($input: SourceInput!) {\n    addSource(input: $input) {\n      raw\n    }\n  }\n": types.AddSourceDocument,
    "\n  mutation UpdateSource($name: String!, $input: SourceInput!) {\n    updateSource(name: $name, input: $input) {\n      raw\n    }\n  }\n": types.UpdateSourceDocument,
    "\n  mutation RemoveSource($name: String!) {\n    removeSource(name: $name) {\n      raw\n    }\n  }\n": types.RemoveSourceDocument,
    "\n  query DetectSource($url: String!, $apiKey: String) {\n    detectSource(url: $url, apiKey: $apiKey) {\n      kind\n      url\n      feed\n      name\n      searchable\n      sample {\n        link\n        title\n        size\n        seeders\n        published\n      }\n    }\n  }\n": types.DetectSourceDocument,
    "\n  mutation AddProfile($input: ProfileInput!) {\n    addProfile(input: $input) {\n      raw\n    }\n  }\n": types.AddProfileDocument,
    "\n  mutation UpdateProfile($name: String!, $input: ProfileInput!) {\n    updateProfile(name: $name, input: $input) {\n      raw\n    }\n  }\n": types.UpdateProfileDocument,
    "\n  mutation RemoveProfile($name: String!) {\n    removeProfile(name: $name) {\n      raw\n    }\n  }\n": types.RemoveProfileDocument,
    "\n  query RenameSuggestions {\n    renameSuggestions {\n      id\n      library\n      managed\n      root\n      src\n      dst\n      reason\n      confidence\n    }\n  }\n": types.RenameSuggestionsDocument,
    "\n  query FileHistory {\n    fileHistory {\n      batch\n      label\n      at\n      count\n      undone\n      operations {\n        kind\n        src\n        dst\n      }\n    }\n  }\n": types.FileHistoryDocument,
    "\n  mutation RefreshRenameSuggestions {\n    refreshRenameSuggestions\n  }\n": types.RefreshRenameSuggestionsDocument,
    "\n  query PreviewRenames($ids: [Int!]!) {\n    previewRenames(ids: $ids) {\n      token\n      renames {\n        id\n        moves {\n          src\n          dst\n        }\n        problems\n      }\n    }\n  }\n": types.PreviewRenamesDocument,
    "\n  mutation ApplyRenames($ids: [Int!]!, $previewToken: String!) {\n    applyRenames(ids: $ids, previewToken: $previewToken) {\n      renamed\n      problems\n    }\n  }\n": types.ApplyRenamesDocument,
    "\n  mutation DismissRenames($ids: [Int!]!) {\n    dismissRenames(ids: $ids)\n  }\n": types.DismissRenamesDocument,
    "\n  mutation UndoFileChanges($batch: String!) {\n    undoFileChanges(batch: $batch) {\n      undone\n      problems\n    }\n  }\n": types.UndoFileChangesDocument,
    "\n  query ExtensionContributions {\n    extensionContributions {\n      settingsPages {\n        extension\n        extensionName\n      }\n      userSections {\n        extension\n        extensionName\n      }\n    }\n  }\n": types.ExtensionContributionsDocument,
    "\n  query ExtensionView($extension: String!) {\n    extensionView(extension: $extension) {\n      ...ExtensionViewFields\n    }\n  }\n": types.ExtensionViewDocument,
    "\n  mutation ExtensionAction($extension: String!, $action: String!, $values: JSON!) {\n    extensionAction(extension: $extension, action: $action, values: $values) {\n      kind\n      to\n      message\n      view {\n        ...ExtensionViewFields\n      }\n    }\n  }\n": types.ExtensionActionDocument,
    "\n  query ExtensionSettings($extension: String!) {\n    extensionSettings(extension: $extension) {\n      ...ExtensionSettingsPage\n    }\n  }\n": types.ExtensionSettingsDocument,
    "\n  mutation SaveExtensionSettings($extension: String!, $values: JSON!) {\n    saveExtensionSettings(extension: $extension, values: $values) {\n      ...ExtensionSettingsPage\n    }\n  }\n": types.SaveExtensionSettingsDocument,
    "\n  fragment ExtensionSettingsPage on ExtensionSettings {\n    extension\n    extensionName\n    fields {\n      ...ExtensionField\n    }\n    values\n    secrets {\n      name\n      state\n    }\n  }\n": types.ExtensionSettingsPageFragmentDoc,
    "\n  query NotificationChannels {\n    notificationChannels {\n      ...ChannelFields\n    }\n  }\n": types.NotificationChannelsDocument,
    "\n  mutation SaveNotificationChannel($extension: String!, $recipient: JSON!, $kinds: [NotificationKind!]) {\n    saveNotificationChannel(extension: $extension, recipient: $recipient, kinds: $kinds) {\n      ...ChannelFields\n    }\n  }\n": types.SaveNotificationChannelDocument,
    "\n  mutation RemoveNotificationChannel($extension: String!) {\n    removeNotificationChannel(extension: $extension)\n  }\n": types.RemoveNotificationChannelDocument,
    "\n  fragment ChannelFields on NotificationChannel {\n    extension\n    extensionName\n    on\n    recipient\n    kinds\n    form {\n      ...ExtensionField\n    }\n  }\n": types.ChannelFieldsFragmentDoc,
    "\n  query Invites {\n    invites {\n      id\n      label\n      createdBy\n      expiresAt\n      maxUses\n      uses\n      revoked\n      scope {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n": types.InvitesDocument,
    "\n  mutation CreateInvite($label: String!, $maxUses: Int!, $expiresInHours: Int!, $email: String, $scope: PermissionOverridesInput) {\n    createInvite(label: $label, maxUses: $maxUses, expiresInHours: $expiresInHours, email: $email, scope: $scope) {\n      link\n    }\n  }\n": types.CreateInviteDocument,
    "\n  mutation RevokeInvite($id: Int!) {\n    revokeInvite(id: $id)\n  }\n": types.RevokeInviteDocument,
    "\n  query SignInProfiles {\n    signInProfiles {\n      key\n      avatar\n      passkey\n    }\n  }\n": types.SignInProfilesDocument,
    "\n  mutation Setup($username: String!, $password: String!) {\n    setup(username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": types.SetupDocument,
    "\n  mutation SignIn($username: String, $profile: String, $password: String!) {\n    signIn(username: $username, profile: $profile, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": types.SignInDocument,
    "\n  mutation StartPasskeySignIn($username: String, $profile: String) {\n    startPasskeySignIn(username: $username, profile: $profile) {\n      challenge\n      options\n    }\n  }\n": types.StartPasskeySignInDocument,
    "\n  mutation FinishPasskeySignIn($challenge: String!, $credential: JSON!) {\n    finishPasskeySignIn(challenge: $challenge, credential: $credential) {\n      user {\n        id\n      }\n    }\n  }\n": types.FinishPasskeySignInDocument,
    "\n  query InstalledExtensions {\n    installedExtensions {\n      ...InstalledExtensionFields\n    }\n    keptExtensionData\n  }\n": types.InstalledExtensionsDocument,
    "\n  query InstalledExtension($extension: String!) {\n    installedExtension(extension: $extension) {\n      ...InstalledExtensionFields\n      logs(limit: 200) {\n        id\n        at\n        level\n        message\n      }\n      failedCalls {\n        id\n        kind\n        summary\n        attempts\n        error\n        failedAt\n      }\n    }\n  }\n": types.InstalledExtensionDocument,
    "\n  mutation InspectExtension($file: Upload, $url: String) {\n    inspectExtension(file: $file, url: $url) {\n      ...ExtensionPackageFields\n    }\n  }\n": types.InspectExtensionDocument,
    "\n  mutation InstallExtension($token: String!, $trustNewKey: Boolean!) {\n    installExtension(token: $token, trustNewKey: $trustNewKey) {\n      ...InstalledExtensionFields\n    }\n  }\n": types.InstallExtensionDocument,
    "\n  mutation UninstallExtension($extension: String!, $removeData: Boolean!) {\n    uninstallExtension(extension: $extension, removeData: $removeData)\n  }\n": types.UninstallExtensionDocument,
    "\n  mutation RemoveExtensionData($extension: String!) {\n    removeExtensionData(extension: $extension)\n  }\n": types.RemoveExtensionDataDocument,
    "\n  mutation SetExtensionEnabled($extension: String!, $enabled: Boolean!) {\n    setExtensionEnabled(extension: $extension, enabled: $enabled) {\n      ...InstalledExtensionFields\n    }\n  }\n": types.SetExtensionEnabledDocument,
    "\n  mutation RetryExtensionCall($extension: String!, $call: Int!) {\n    retryExtensionCall(extension: $extension, call: $call)\n  }\n": types.RetryExtensionCallDocument,
    "\n  mutation PinExtensionKey($extension: String!, $key: String!) {\n    pinExtensionKey(extension: $extension, key: $key) {\n      ...InstalledExtensionFields\n    }\n  }\n": types.PinExtensionKeyDocument,
    "\n  mutation UnpinExtensionKey($extension: String!) {\n    unpinExtensionKey(extension: $extension) {\n      ...InstalledExtensionFields\n    }\n  }\n": types.UnpinExtensionKeyDocument,
    "\n  mutation SaveMusicConfig($music: MusicConfigInput!) {\n    updateSettings(patch: { music: $music }) {\n      music {\n        onlineLyrics\n      }\n    }\n  }\n": types.SaveMusicConfigDocument,
    "\n  query AppPasswords {\n    appPasswords {\n      id\n      name\n      createdAt\n      lastUsed\n      client\n    }\n  }\n": types.AppPasswordsDocument,
    "\n  mutation CreateAppPassword($name: String!) {\n    createAppPassword(name: $name) {\n      secret\n      password {\n        id\n        name\n      }\n    }\n  }\n": types.CreateAppPasswordDocument,
    "\n  mutation DeleteAppPassword($id: Int!) {\n    deleteAppPassword(id: $id)\n  }\n": types.DeleteAppPasswordDocument,
    "\n  query Users {\n    users {\n      ...Viewer\n      createdAt\n      lastSeen\n      overrides {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n": types.UsersDocument,
    "\n  mutation SetPermissionDefaults($permissions: PermissionsInput!) {\n    setPermissionDefaults(permissions: $permissions) {\n      ...PermissionsFields\n    }\n  }\n": types.SetPermissionDefaultsDocument,
    "\n  mutation UpdateUser($id: Int!, $input: UserPatch!) {\n    updateUser(id: $id, input: $input) {\n      id\n    }\n  }\n": types.UpdateUserDocument,
    "\n  mutation DeleteUser($id: Int!) {\n    deleteUser(id: $id)\n  }\n": types.DeleteUserDocument,
    "\n  mutation CreateUser($input: NewUser!) {\n    createUser(input: $input) {\n      id\n    }\n  }\n": types.CreateUserDocument,
    "\n  query PermissionDefaults {\n    permissionDefaults {\n      ...PermissionsFields\n    }\n  }\n": types.PermissionDefaultsDocument,
    "\n  query TitleSeries($id: Int!) {\n    title(id: $id) {\n      series {\n        ...SeriesFields\n      }\n    }\n  }\n": types.TitleSeriesDocument,
    "\n  query TitleSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n": types.TitleScheduleDocument,
    "\n  mutation ManageTitle($titleId: Int!) {\n    manageTitle(titleId: $titleId) {\n      id\n    }\n  }\n": types.ManageTitleDocument,
    "\n  mutation UpdateSeries($id: Int!, $patch: SeriesPatch!) {\n    updateSeries(id: $id, patch: $patch) {\n      ...SeriesFields\n    }\n  }\n": types.UpdateSeriesDocument,
    "\n  mutation RefreshSeriesSchedule($id: Int!) {\n    refreshSeriesSchedule(id: $id) {\n      id\n    }\n  }\n": types.RefreshSeriesScheduleDocument,
    "\n  mutation RemoveSeries($id: Int!) {\n    removeSeries(id: $id)\n  }\n": types.RemoveSeriesDocument,
    "\n  query NamingPreview($id: Int!, $file: String!) {\n    series(id: $id) {\n      namingPreview(file: $file) {\n        samples\n        error\n      }\n    }\n  }\n": types.NamingPreviewDocument,
    "\n  query Transfers {\n    downloadEngine {\n      downloadRate\n      killSwitch\n    }\n    downloads {\n      id\n      state\n      size\n      live {\n        done\n      }\n    }\n  }\n": types.TransfersDocument,
    "\n  mutation SignOut {\n    signOut\n  }\n": types.SignOutDocument,
    "\n  query Search($query: String!) {\n    musicSearch(query: $query, limit: 5) {\n      artists {\n        id\n        name\n        cover\n        albumCount\n      }\n      albums {\n        id\n        name\n        artist\n        cover\n        year\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n    search(query: $query) {\n      titles {\n        ...Card\n      }\n      videos {\n        id\n        label\n        name\n        title {\n          name\n        }\n      }\n    }\n  }\n": types.SearchDocument,
    "\n  query RecentTitles($ids: [Int!]!) {\n    titles(ids: $ids) {\n      id\n    }\n  }\n": types.RecentTitlesDocument,
    "\n  query DownloadStates {\n    downloads {\n      id\n      state\n    }\n  }\n": types.DownloadStatesDocument,
    "\n  mutation PauseDownloads($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n": types.PauseDownloadsDocument,
    "\n  mutation ResumeDownloads($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n": types.ResumeDownloadsDocument,
    "\n  query Releases($seriesId: Int!, $season: Int!, $episodes: [Int!]!, $query: String) {\n    series(id: $seriesId) {\n      releases(season: $season, episodes: $episodes, query: $query) {\n        ...ReleaseCandidateFields\n      }\n    }\n  }\n": types.ReleasesDocument,
    "\n  mutation GrabRelease($release: ReleaseInput!, $seriesId: Int, $episodes: [EpisodeNumberInput!]!) {\n    grabRelease(release: $release, seriesId: $seriesId, episodes: $episodes) {\n      id\n    }\n  }\n": types.GrabReleaseDocument,
    "\n  mutation DeleteDownloaded($seriesId: Int!, $season: Int) {\n    deleteDownloaded(seriesId: $seriesId, season: $season) {\n      undone\n      problems\n    }\n  }\n": types.DeleteDownloadedDocument,
    "\n  mutation LookForAgain($seriesId: Int!, $season: Int, $episode: Int) {\n    lookForAgain(seriesId: $seriesId, season: $season, episode: $episode)\n  }\n": types.LookForAgainDocument,
    "\n  query Libraries {\n    libraries {\n      name\n      kind\n      showCount\n      movieCount\n      albumCount\n      trackCount\n      bookCount\n    }\n  }\n": types.LibrariesDocument,
    "\n  query Settings {\n    settings {\n      ...SettingsFields\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": types.SettingsDocument,
    "\n  fragment SchemeFields on ColorScheme {\n    id\n    name\n    builtIn\n    published\n    editable\n    code\n    shareCode\n    forkedFrom {\n      id\n      name\n    }\n    palette {\n      seeds {\n        name\n        value\n      }\n      overrides {\n        name\n        value\n      }\n      tokens {\n        name\n        value\n      }\n      warnings {\n        foreground\n        background\n        ratio\n        minimum\n      }\n    }\n  }\n": types.SchemeFieldsFragmentDoc,
    "\n  query Appearance {\n    appearance {\n      mode\n      style\n      mediaTint\n      light {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n      dark {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n    }\n  }\n": types.AppearanceDocument,
    "\n  query Clip($id: Int!) {\n    clip(id: $id) {\n      ...ClipFields\n    }\n  }\n": types.ClipDocument,
    "\n  query RenderingClips {\n    clips(scope: RENDERING) {\n      ...ClipFields\n    }\n  }\n": types.RenderingClipsDocument,
    "\n  query Status {\n    server {\n      setupRequired\n      clips\n      subtitles\n      downloads\n      sources\n      smtp\n      email\n      publicUrl\n    }\n    viewer {\n      ...Viewer\n    }\n  }\n": types.StatusDocument,
    "\n  query People {\n    users {\n      ...Person\n    }\n  }\n": types.PeopleDocument,
    "\n  fragment InboxFields on Inbox {\n    items {\n      ...NotificationFields\n    }\n    unread\n  }\n": types.InboxFieldsFragmentDoc,
    "\n  query Inbox {\n    notifications {\n      ...InboxFields\n    }\n  }\n": types.InboxDocument,
    "\n  mutation MarkNotificationsRead($ids: [Int!]) {\n    markNotificationsRead(ids: $ids) {\n      ...InboxFields\n    }\n  }\n": types.MarkNotificationsReadDocument,
    "\n  mutation DeleteNotifications($id: Int) {\n    deleteNotifications(id: $id) {\n      ...InboxFields\n    }\n  }\n": types.DeleteNotificationsDocument,
    "\n  query LibraryAlbums($library: String!, $sort: AlbumSort!) {\n    albums(library: $library, sort: $sort, limit: 5000) {\n      ...AlbumCard\n    }\n  }\n": types.LibraryAlbumsDocument,
    "\n  query LibraryArtists($library: String!) {\n    artists(library: $library) {\n      ...ArtistCard\n    }\n  }\n": types.LibraryArtistsDocument,
    "\n  query LibrarySongs($library: String!, $query: String!) {\n    songs(library: $library, query: $query, limit: 300) {\n      ...MusicTrack\n    }\n  }\n": types.LibrarySongsDocument,
    "\n  query Playlists {\n    playlists {\n      ...PlaylistCard\n    }\n  }\n": types.PlaylistsDocument,
    "\n  query PlayQueue {\n    playQueue {\n      tracks {\n        ...MusicTrack\n      }\n      current\n      position\n      shuffled\n      repeat\n      changedBy\n      updatedAt\n    }\n  }\n": types.PlayQueueDocument,
    "\n  query Track($id: Int!) {\n    track(id: $id) {\n      ...MusicTrack\n    }\n  }\n": types.TrackDocument,
    "\n  mutation SavePlayQueue($input: QueueInput!) {\n    savePlayQueue(input: $input) {\n      updatedAt\n    }\n  }\n": types.SavePlayQueueDocument,
    "\n  mutation MeasureLoudness($trackId: Int!) {\n    measureLoudness(trackId: $trackId) {\n      ...MusicTrack\n    }\n  }\n": types.MeasureLoudnessDocument,
    "\n  mutation Played($trackId: Int!) {\n    played(trackId: $trackId)\n  }\n": types.PlayedDocument,
    "\n  mutation NowPlaying($trackId: Int, $position: Float!, $paused: Boolean!) {\n    nowPlaying(trackId: $trackId, position: $position, paused: $paused)\n  }\n": types.NowPlayingDocument,
    "\n  mutation Star($kind: MusicKind!, $id: Int!, $starred: Boolean!) {\n    star(kind: $kind, id: $id, starred: $starred)\n  }\n": types.StarDocument,
    "\n  query Lyrics($trackId: Int!) {\n    lyrics(trackId: $trackId) {\n      synced\n      source\n      lines {\n        start\n        text\n      }\n    }\n  }\n": types.LyricsDocument,
    "\n  query SimilarTracks($trackId: Int!, $exclude: [Int!]!) {\n    similarTracks(trackId: $trackId, count: 25, exclude: $exclude) {\n      ...MusicTrack\n    }\n  }\n": types.SimilarTracksDocument,
    "\n  query AlbumTracks($id: Int!) {\n    album(id: $id) {\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": types.AlbumTracksDocument,
    "\n  query PlaylistNames {\n    playlists {\n      id\n      name\n      mine\n    }\n  }\n": types.PlaylistNamesDocument,
    "\n  mutation AddToPlaylist($id: Int!, $tracks: [Int!]!) {\n    addToPlaylist(id: $id, tracks: $tracks) {\n      id\n      name\n    }\n  }\n": types.AddToPlaylistDocument,
    "\n  mutation CreatePlaylist($name: String!, $tracks: [Int!]!) {\n    createPlaylist(name: $name, tracks: $tracks) {\n      id\n      name\n    }\n  }\n": types.CreatePlaylistDocument,
    "\n  mutation StartListenRoom($input: NewListenRoom!) {\n    startListenRoom(input: $input) {\n      code\n    }\n  }\n": types.StartListenRoomDocument,
    "\n  query ClipAllowance {\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n": types.ClipAllowanceDocument,
    "\n  mutation UpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n": types.UpdateClipDocument,
    "\n  mutation ShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n": types.ShareClipDocument,
    "\n  mutation CreateClip($input: NewClip!) {\n    createClip(input: $input) {\n      ...ClipFields\n    }\n  }\n": types.CreateClipDocument,
    "\n  query Playback($id: Int!) {\n    video(id: $id) {\n      ...Playback\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": types.PlaybackDocument,
    "\n  query RoomPlayback($code: String!, $id: Int!) {\n    room(code: $code) {\n      video(id: $id) {\n        ...Playback\n      }\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n": types.RoomPlaybackDocument,
    "\n  mutation SaveProgress($videoId: Int!, $position: Float!, $duration: Float!) {\n    saveProgress(videoId: $videoId, position: $position, duration: $duration) {\n      id\n    }\n  }\n": types.SaveProgressDocument,
    "\n  mutation TakeScreenshot($input: NewScreenshot!) {\n    takeScreenshot(input: $input) {\n      ...ClipFields\n    }\n  }\n": types.TakeScreenshotDocument,
    "\n  mutation StartRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n": types.StartRoomDocument,
    "\n  query PlayerSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n": types.PlayerScheduleDocument,
    "\n  query PlayerOverview($id: Int!, $videoId: Int!) {\n    title(id: $id) {\n      overview\n    }\n    video(id: $videoId) {\n      overview\n    }\n  }\n": types.PlayerOverviewDocument,
    "\n  query Room($code: String!) {\n    room(code: $code) {\n      code\n      signedIn\n      isHost\n      canShare\n      canInvite\n      title {\n        id\n        name\n        backdrop\n      }\n    }\n  }\n": types.RoomDocument,
    "\n  subscription Events {\n    events {\n      __typename\n      ... on ConfigChanged {\n        error\n      }\n      ... on ScanFinished {\n        library\n      }\n      ... on LibraryChanged {\n        library\n      }\n      ... on MetadataChanged {\n        titleId\n        status\n      }\n      ... on ListChanged {\n        list\n      }\n      ... on SeriesChanged {\n        seriesId\n      }\n      ... on EpisodesImported {\n        library\n      }\n      ... on NotificationReceived {\n        notification {\n          ...NotificationFields\n        }\n      }\n      ... on ClipChanged {\n        clipId\n        state\n        progress\n      }\n      ... on QueueChanged {\n        by\n      }\n      ... on PlaybackChanged {\n        client\n        trackId\n        position\n        paused\n      }\n      ... on ExtensionViewChanged {\n        extension\n      }\n    }\n  }\n": types.EventsDocument,
    "\n  query Album($id: Int!) {\n    album(id: $id) {\n      ...AlbumCard\n      coverTint\n      library\n      releaseDate\n      originalDate\n      genres\n      releaseTypes\n      labels\n      discTitles {\n        disc\n        title\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": types.AlbumDocument,
    "\n  query MoreByArtist($id: Int!) {\n    artist(id: $id) {\n      albums {\n        ...AlbumCard\n      }\n    }\n  }\n": types.MoreByArtistDocument,
    "\n  query Artist($id: Int!) {\n    artist(id: $id) {\n      ...ArtistCard\n      coverTint\n      albums {\n        ...AlbumCard\n        releaseTypes\n      }\n      appearsOn {\n        ...AlbumCard\n      }\n      topTracks(count: 200) {\n        ...MusicTrack\n      }\n    }\n  }\n": types.ArtistDocument,
    "\n  query Calendar($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n": types.CalendarDocument,
    "\n  query Clips($scope: ClipScope!, $kind: ClipKind, $book: Int) {\n    clips(scope: $scope, kind: $kind, book: $book) {\n      ...ClipFields\n    }\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n": types.ClipsDocument,
    "\n  mutation RenderClip($id: Int!) {\n    renderClip(id: $id) {\n      ...ClipFields\n    }\n  }\n": types.RenderClipDocument,
    "\n  mutation ClipsUpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n": types.ClipsUpdateClipDocument,
    "\n  mutation ClipsShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n": types.ClipsShareClipDocument,
    "\n  mutation UnshareClip($id: Int!, $userId: Int!) {\n    unshareClip(id: $id, userId: $userId) {\n      ...ClipFields\n    }\n  }\n": types.UnshareClipDocument,
    "\n  mutation DeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n": types.DeleteClipDocument,
    "\n  mutation HideClip($id: Int!) {\n    hideClip(id: $id)\n  }\n": types.HideClipDocument,
    "\n  query AddMedia($query: String, $kind: AddMediaKind, $source: String) {\n    addMedia(query: $query, kind: $kind, source: $source) {\n      hasSources\n      sources\n      errors\n      libraries {\n        name\n        kind\n        managed\n      }\n      recommendations {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      shows {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      movies {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      books {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      music {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n    }\n  }\n": types.AddMediaDocument,
    "\n  query Downloads {\n    downloads {\n      ...DownloadFields\n    }\n  }\n": types.DownloadsDocument,
    "\n  query Engine {\n    downloadEngine {\n      ...EngineFields\n    }\n  }\n": types.EngineDocument,
    "\n  mutation DownloadsPause($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n": types.DownloadsPauseDocument,
    "\n  mutation DownloadsResume($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n": types.DownloadsResumeDocument,
    "\n  mutation DownloadsRecheck($ids: [Int!]!) {\n    recheckDownloads(ids: $ids) {\n      id\n    }\n  }\n": types.DownloadsRecheckDocument,
    "\n  mutation ImportDownload($id: Int!) {\n    importDownload(id: $id) {\n      id\n    }\n  }\n": types.ImportDownloadDocument,
    "\n  mutation RemoveDownloads($ids: [Int!]!, $deleteFiles: Boolean!) {\n    removeDownloads(ids: $ids, deleteFiles: $deleteFiles)\n  }\n": types.RemoveDownloadsDocument,
    "\n  query Home {\n    home {\n      continueWatching {\n        position\n        upNext\n        newEpisode\n        watchedAt\n        video {\n          id\n          label\n          name\n          still\n          duration\n          title {\n            id\n            name\n            poster\n            backdrop\n            posterTint\n            backdropTint\n          }\n        }\n      }\n      recentlyAdded {\n        library\n        titles {\n          ...Card\n        }\n      }\n      popularHere {\n        people\n        title {\n          ...Card\n        }\n      }\n    }\n  }\n": types.HomeDocument,
    "\n  query ComingUp($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n": types.ComingUpDocument,
    "\n  query MusicHome {\n    musicHome {\n      recentlyPlayed {\n        ...AlbumCard\n      }\n      recentlyAdded {\n        ...AlbumCard\n      }\n    }\n  }\n": types.MusicHomeDocument,
    "\n  query Invite($token: String!) {\n    invite(token: $token) {\n      expiresAt\n      libraries\n    }\n  }\n": types.InviteDocument,
    "\n  mutation AcceptInvite($token: String!, $username: String!, $password: String!) {\n    acceptInvite(token: $token, username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": types.AcceptInviteDocument,
    "\n  query Library($name: String!) {\n    library(name: $name) {\n      titles {\n        ...Card\n      }\n    }\n  }\n": types.LibraryDocument,
    "\n  query AccountLink($code: String!) {\n    accountLink(code: $code) {\n      extensionName\n      identity\n      can\n    }\n  }\n": types.AccountLinkDocument,
    "\n  mutation ConfirmAccountLink($code: String!) {\n    confirmAccountLink(code: $code) {\n      extension\n    }\n  }\n": types.ConfirmAccountLinkDocument,
    "\n  query ListenRoom($code: String!) {\n    listenRoom(code: $code) {\n      code\n      hostName\n      signedIn\n      isHost\n      canShare\n      canInvite\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": types.ListenRoomDocument,
    "\n  query Playlist($id: Int!) {\n    playlist(id: $id) {\n      ...PlaylistCard\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n": types.PlaylistDocument,
    "\n  mutation UpdatePlaylist($id: Int!, $input: PlaylistInput!) {\n    updatePlaylist(id: $id, input: $input) {\n      id\n    }\n  }\n": types.UpdatePlaylistDocument,
    "\n  mutation DeletePlaylist($id: Int!) {\n    deletePlaylist(id: $id)\n  }\n": types.DeletePlaylistDocument,
    "\n  query Requests {\n    requests {\n      id\n      user {\n        ...Person\n      }\n      name\n      kind\n      year\n      poster\n      library\n      state\n      title {\n        id\n      }\n      note\n      createdAt\n      have\n      aired\n    }\n  }\n": types.RequestsDocument,
    "\n  mutation ApproveRequest($id: Int!) {\n    approveRequest(id: $id) {\n      id\n    }\n  }\n": types.ApproveRequestDocument,
    "\n  mutation DeclineRequest($id: Int!) {\n    declineRequest(id: $id) {\n      id\n    }\n  }\n": types.DeclineRequestDocument,
    "\n  mutation DeleteRequest($id: Int!) {\n    deleteRequest(id: $id)\n  }\n": types.DeleteRequestDocument,
    "\n  query PasswordReset($token: String!) {\n    passwordReset(token: $token)\n  }\n": types.PasswordResetDocument,
    "\n  mutation RequestPasswordReset($who: String!) {\n    requestPasswordReset(who: $who)\n  }\n": types.RequestPasswordResetDocument,
    "\n  mutation ResetPassword($token: String!, $password: String!) {\n    resetPassword(token: $token, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n": types.ResetPasswordDocument,
    "\n  mutation Scan($library: String) {\n    scan(library: $library)\n  }\n": types.ScanDocument,
    "\n  mutation AddLibrary($input: LibraryInput!) {\n    addLibrary(input: $input) {\n      raw\n    }\n  }\n": types.AddLibraryDocument,
    "\n  mutation UpdateLibrary($name: String!, $input: LibraryInput!) {\n    updateLibrary(name: $name, input: $input) {\n      raw\n    }\n  }\n": types.UpdateLibraryDocument,
    "\n  mutation RemoveLibrary($name: String!) {\n    removeLibrary(name: $name) {\n      raw\n    }\n  }\n": types.RemoveLibraryDocument,
    "\n  query Folders($path: String) {\n    folders(path: $path) {\n      path\n      parent\n      home\n      folders {\n        name\n        path\n      }\n    }\n  }\n": types.FoldersDocument,
    "\n  mutation SaveServer($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n": types.SaveServerDocument,
    "\n  query Passkeys {\n    viewer {\n      passkeys {\n        id\n        name\n        createdAt\n        lastUsed\n      }\n    }\n  }\n": types.PasskeysDocument,
    "\n  mutation StartPasskeyRegistration($name: String) {\n    startPasskeyRegistration(name: $name) {\n      challenge\n      options\n    }\n  }\n": types.StartPasskeyRegistrationDocument,
    "\n  mutation FinishPasskeyRegistration($challenge: String!, $credential: JSON!) {\n    finishPasskeyRegistration(challenge: $challenge, credential: $credential) {\n      id\n    }\n  }\n": types.FinishPasskeyRegistrationDocument,
    "\n  mutation DeletePasskey($id: Int!) {\n    deletePasskey(id: $id) {\n      id\n    }\n  }\n": types.DeletePasskeyDocument,
    "\n  query LinkedAccounts {\n    linkedAccounts {\n      extension\n      extensionName\n      identity\n      linkedAt\n    }\n  }\n": types.LinkedAccountsDocument,
    "\n  mutation UnlinkAccount($extension: String!) {\n    unlinkAccount(extension: $extension)\n  }\n": types.UnlinkAccountDocument,
    "\n  mutation ChangePassword($current: String!, $new: String!) {\n    changePassword(current: $current, new: $new)\n  }\n": types.ChangePasswordDocument,
    "\n  query MyEmail {\n    viewer {\n      email\n    }\n  }\n": types.MyEmailDocument,
    "\n  mutation SetEmail($email: String, $password: String!) {\n    setEmail(email: $email, password: $password)\n  }\n": types.SetEmailDocument,
    "\n  mutation SendTestEmail($to: String!) {\n    sendTestEmail(to: $to)\n  }\n": types.SendTestEmailDocument,
    "\n  mutation ReplaceConfig($text: String!) {\n    replaceConfig(text: $text) {\n      raw\n    }\n  }\n": types.ReplaceConfigDocument,
    "\n  query SkippedFiles {\n    skippedFiles {\n      library\n      path\n      reason\n    }\n  }\n": types.SkippedFilesDocument,
    "\n  query Title($id: Int!) {\n    title(id: $id) {\n      ...TitleDetail\n    }\n  }\n": types.TitleDocument,
    "\n  query Similar($id: Int!) {\n    title(id: $id) {\n      similar {\n        recommendations {\n          ...DiscoverResultFields\n        }\n        alsoWatched {\n          ...Card\n        }\n      }\n    }\n  }\n": types.SimilarDocument,
    "\n  query MatchCandidates($id: Int!, $query: String, $provider: Provider) {\n    title(id: $id) {\n      matchCandidates(query: $query, provider: $provider) {\n        query\n        results {\n          provider\n          id\n          name\n          year\n          poster\n          overview\n        }\n      }\n    }\n  }\n": types.MatchCandidatesDocument,
    "\n  query TitleDownloads {\n    downloads {\n      id\n      state\n      seriesId\n      episodes {\n        season\n        episode\n      }\n      live {\n        stage\n        progress\n        downloadRate\n        eta\n      }\n    }\n  }\n": types.TitleDownloadsDocument,
    "\n  mutation SetWatched($videoIds: [Int!]!, $watched: Boolean!) {\n    setWatched(videoIds: $videoIds, watched: $watched) {\n      id\n    }\n  }\n": types.SetWatchedDocument,
    "\n  mutation SetTitleWatched($id: Int!, $watched: Boolean!) {\n    setTitleWatched(id: $id, watched: $watched) {\n      id\n    }\n  }\n": types.SetTitleWatchedDocument,
    "\n  mutation RefreshTitle($id: Int!) {\n    refreshTitle(id: $id) {\n      id\n    }\n  }\n": types.RefreshTitleDocument,
    "\n  mutation StartTitleRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n": types.StartTitleRoomDocument,
    "\n  mutation MatchTitle($id: Int!, $provider: Provider!, $providerId: String!) {\n    matchTitle(id: $id, provider: $provider, providerId: $providerId) {\n      id\n    }\n  }\n": types.MatchTitleDocument,
    "\n  query SearchSubtitles($videoId: Int!, $languages: [String!], $query: String) {\n    searchSubtitles(videoId: $videoId, languages: $languages, query: $query) {\n      fileId\n      fileName\n      language\n      release\n      fps\n      downloadCount\n      hearingImpaired\n      foreignPartsOnly\n      aiTranslated\n      machineTranslated\n      fromTrusted\n      moviehashMatch\n      uploader\n    }\n  }\n": types.SearchSubtitlesDocument,
    "\n  mutation DownloadSubtitle($input: DownloadSubtitleInput!) {\n    downloadSubtitle(input: $input) {\n      filename\n      remaining\n      resetTime\n    }\n  }\n": types.DownloadSubtitleDocument,
    "\n  query Wanted {\n    wanted {\n      seriesId\n      title {\n        id\n        poster\n        backdrop\n      }\n      show\n      season\n      episode\n      name\n      airAt\n      aired\n      state\n      attempts\n      searchedAt\n      nextSearch\n    }\n  }\n": types.WantedDocument,
};

/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "fragment Person on User {\n  id\n  username\n  avatar\n}\n\nfragment PermissionsFields on Permissions {\n  allLibraries\n  libraries\n  request\n  autoApprove\n  requestLimit\n  manageRequests\n  manageShows\n  downloads\n  editMetadata\n  watchTogether\n  shareLinks\n  clip\n  clipMaxLength\n  clipLimit\n  clipStorage\n  clipLinks\n  offlineDownloads\n  invite\n  inviteLimit\n  manageExtensions\n}\n\nfragment Viewer on User {\n  ...Person\n  isAdmin\n  permissions {\n    ...PermissionsFields\n  }\n}\n\nfragment Card on Title {\n  id\n  kind\n  library\n  name\n  year\n  poster\n  backdrop\n  watchedCount\n  videoCount\n  progress\n  freshCount\n}\n\nfragment VideoRow on Video {\n  id\n  season\n  episode\n  episodeEnd\n  label\n  name\n  overview\n  still\n  customStill\n  airDate\n  duration\n  position\n  finished\n}\n\nfragment TitleDetail on Title {\n  ...Card\n  posterTint\n  backdropTint\n  customPoster\n  customBackdrop\n  overview\n  genres\n  rating\n  path\n  matchState\n  provider\n  providerId\n  libraryProvider\n  seasons {\n    number\n    name\n    title\n    overview\n    poster\n    episodes {\n      ...VideoRow\n    }\n  }\n  movie {\n    ...VideoRow\n  }\n  nextUp {\n    resuming\n    video {\n      ...VideoRow\n    }\n  }\n}\n\nfragment Playback on Video {\n  id\n  still\n  label\n  name\n  position\n  finished\n  title {\n    id\n    kind\n    name\n    backdrop\n  }\n  previous {\n    id\n    label\n    name\n  }\n  next {\n    id\n    still\n    label\n    name\n  }\n  media {\n    duration\n    video {\n      index\n      codec\n      codecString\n      width\n      height\n      fps\n      bitDepth\n      hdr\n    }\n    audio {\n      index\n      codec\n      codecString\n      channels\n      language\n      title\n      default\n    }\n    subtitles {\n      id\n      codec\n      language\n      title\n      default\n      forced\n      supported\n      image\n    }\n    fonts {\n      index\n      filename\n    }\n    chapters {\n      start\n      end\n      title\n    }\n  }\n}\n\nfragment TranscodingFields on Transcoding {\n  vaapi\n  vaapiError\n  nvenc\n  nvencError\n  softwareH264\n}\n\nfragment DiscoverResultFields on DiscoverResult {\n  category\n  provider\n  id\n  name\n  romaji\n  year\n  poster\n  overview\n  library\n  titleId\n  seriesId\n  monitor\n  requestState\n  because\n}\n\nfragment ClipFields on Clip {\n  id\n  kind\n  screenshot\n  name\n  mine\n  canManage\n  owner {\n    ...Person\n  }\n  source {\n    video {\n      id\n    }\n    title {\n      id\n    }\n    book {\n      id\n      title\n      cover\n      coverTint\n    }\n    name\n    kind\n    label\n    year\n    status\n  }\n  quote {\n    text\n    author\n  }\n  start\n  end\n  audio\n  subtitles\n  quality {\n    height\n    halfRate\n  }\n  state\n  progress\n  error\n  bytes\n  width\n  height\n  fps\n  renderedAt\n  createdAt\n  sharedAt\n  public\n  link\n  linkLive\n  recipients {\n    user {\n      ...Person\n    }\n    sharedAt\n    hidden\n  }\n  file\n  poster\n}\n\nfragment ClipAllowanceFields on ClipAllowance {\n  canClip\n  canLink\n  maxLength\n  bytes\n  rendered\n  storage\n  limit\n  customDefaultFont\n}\n\nfragment NotificationFields on Notification {\n  id\n  kind\n  priority\n  title\n  body\n  image\n  link\n  actor {\n    ...Person\n  }\n  createdAt\n  expiresAt\n  readAt\n}\n\nfragment DownloadFields on Download {\n  category\n  id\n  name\n  seriesId\n  seriesName\n  title {\n    id\n  }\n  poster\n  episodes {\n    season\n    episode\n  }\n  source\n  size\n  savePath\n  state\n  importState\n  importError\n  importMode\n  error\n  addedAt\n  finishedAt\n  importedAt\n  requestedBy {\n    username\n  }\n  live {\n    stage\n    paused\n    progress\n    downloadRate\n    uploadRate\n    done\n    uploaded\n    ratio\n    peers\n    seeds\n    seedingSeconds\n    eta\n    pieces\n  }\n  seedGoal {\n    ratio\n    seconds\n  }\n}\n\nfragment EngineFields on DownloadEngine {\n  version\n  downloadRate\n  uploadRate\n  active\n  killSwitch\n  listening\n  listenError\n  slowHours\n  downloadPath\n}\n\nfragment SeriesEpisodeFields on SeriesEpisode {\n  season\n  episode\n  absolute\n  name\n  airAt\n  aired\n  state\n  attempts\n  searchedAt\n  nextSearch\n  downloadId\n  video {\n    id\n  }\n}\n\nfragment SeedingFields on Seeding {\n  ratio\n  time\n  idle\n  then\n}\n\nfragment SeriesFields on Series {\n  id\n  monitor\n  status\n  next {\n    ...SeriesEpisodeFields\n  }\n  title {\n    id\n  }\n  library\n  managed\n  path\n  name\n  year\n  poster\n  overview\n  provider\n  providerId\n  profile\n  effectiveProfile\n  sources\n  groups\n  aliases\n  knownAs\n  numbering\n  naming\n  style {\n    file\n    folder\n    agreement\n    samples\n  }\n  seeding {\n    ...SeedingFields\n  }\n  scheduleAt\n  addedAt\n  counts {\n    have\n    wanted\n    missing\n    grabbed\n    total\n    upcoming\n    skipped\n  }\n  episodes {\n    ...SeriesEpisodeFields\n  }\n}\n\nfragment ReleaseCandidateFields on ReleaseCandidate {\n  release {\n    title\n    source\n    link\n    infoHash\n    size\n    seeders\n    leechers\n    published\n    page\n  }\n  attributes {\n    group\n    resolution\n    codec\n    source\n    dualAudio\n    version\n    proper\n    tenBit\n  }\n  episodes {\n    season\n    episode\n  }\n  batch\n  verdict {\n    accepted\n    score\n    rejections\n    warnings\n    nonstandard\n  }\n}\n\nfragment CalendarEntryFields on CalendarEntry {\n  seriesId\n  title {\n    id\n  }\n  library\n  show\n  poster\n  backdrop\n  backdropTint\n  monitor\n  season\n  episode\n  absolute\n  name\n  airAt\n  state\n  video {\n    id\n  }\n  download {\n    stage\n    progress\n    downloadRate\n    eta\n  }\n}\n\nfragment SettingsFields on Settings {\n  network {\n    host\n    port\n    cors\n    trustedProxies\n    publicUrl\n  }\n  log {\n    level\n  }\n  scan {\n    watch\n    interval\n  }\n  metadata {\n    tmdbApiKey\n    language\n  }\n  subtitles {\n    apiKey\n    username\n    password\n    languages\n    autoDownload\n  }\n  transcode {\n    hardware\n    vaapiDevice\n    cudaDevice\n  }\n  clips {\n    enabled\n    path\n    publicLinks\n    concurrency\n    maxStorage\n    fontsDir\n    defaultFont\n  }\n  music {\n    onlineLyrics\n    lyricsUrl\n    analyzeLoudness\n  }\n  downloads {\n    path\n    import\n    port\n    upnp\n    dht\n    maxActive\n    downloadLimit\n    uploadLimit\n    slowDownloadLimit\n    slowUploadLimit\n    slowFrom\n    slowTo\n    bindInterface\n    proxy\n    seeding {\n      ...SeedingFields\n    }\n  }\n  automation {\n    defaultMonitor\n    rssInterval\n    retry {\n      every\n      until\n    }\n    renameSuggestions\n  }\n  requests {\n    monitor\n  }\n  signIn {\n    style\n    publicProfiles\n  }\n  smtp {\n    host\n    port\n    security\n    username\n    password\n    from\n  }\n  tailscale {\n    detect\n    socket\n    expose\n    httpsPort\n  }\n  tailscaleStatus {\n    state\n    dnsName\n    ips\n    https\n    funnel\n    url\n    warning\n    serveError\n  }\n  publicUrl\n  sources {\n    name\n    kind\n    url\n    feed\n    apiKey\n    categories\n    enabled\n    downloadPath\n    seeding {\n      ...SeedingFields\n    }\n  }\n  profiles {\n    name\n    resolutions\n    groups\n    require\n    reject\n    minSize\n    maxSize\n    codecs\n    preferDualAudio\n    batches\n    minSeeders\n  }\n  libraries {\n    name\n    path\n    kind\n    metadataProvider\n    managed\n    profile\n    downloadPath\n    resolvedPath\n    exists\n    error\n    titleCount\n    skippedCount\n  }\n  raw\n  error\n  paths {\n    config\n    data\n    log\n  }\n}\n\nfragment MusicTrack on Track {\n  id\n  title\n  artist\n  artists {\n    id\n    name\n  }\n  album\n  albumId\n  albumArtist\n  library\n  disc\n  number\n  year\n  duration\n  codec\n  suffix\n  lossless\n  bitrate\n  sampleRate\n  bitDepth\n  channels\n  size\n  file\n  flac\n  cover\n  coverTint\n  gains {\n    trackGain\n    trackPeak\n    albumGain\n    albumPeak\n    pending\n  }\n  starred\n  rating\n  playCount\n}\n\nfragment AlbumCard on Album {\n  id\n  name\n  artist\n  artists {\n    id\n    name\n  }\n  year\n  cover\n  trackCount\n  duration\n  compilation\n  starred\n  playCount\n  addedAt\n}\n\nfragment ArtistCard on Artist {\n  id\n  name\n  albumCount\n  trackCount\n  cover\n  starred\n}\n\nfragment PlaylistCard on Playlist {\n  id\n  name\n  comment\n  public\n  mine\n  trackCount\n  duration\n  covers\n  owner {\n    id\n    username\n  }\n}\n\nfragment BookCard on Book {\n  id\n  library\n  title\n  authors\n  series\n  seriesIndex\n  year\n  cover\n  length\n  addedAt\n  reading {\n    position\n    progress\n    finished\n    updatedAt\n  }\n}\n\nfragment BookDetail on Book {\n  ...BookCard\n  description\n  publisher\n  published\n  language\n  isbn\n  genres\n  format\n  chapterCount\n  pages\n  rating\n  size\n  provider\n  providerUrl\n  fetched\n  coverTint\n  content\n  files\n  file\n}\n\nfragment QuoteMark on Clip {\n  id\n  name\n  mine\n  canManage\n  public\n  link\n  linkLive\n  createdAt\n  sharedAt\n  owner {\n    ...Person\n  }\n  source {\n    label\n  }\n  quote {\n    text\n    range {\n      start\n      end\n    }\n  }\n  recipients {\n    user {\n      ...Person\n    }\n  }\n}\n\nfragment ExtensionField on FormField {\n  name\n  label\n  help\n  kind\n  range {\n    min\n    max\n    integer\n  }\n  choices {\n    value\n    label\n  }\n  each {\n    kind\n    range {\n      min\n      max\n      integer\n    }\n    choices {\n      value\n      label\n    }\n  }\n  libraries\n  default\n  required\n}\n\nfragment ExtensionViewFields on ExtensionView {\n  extension\n  extensionName\n  nodes {\n    id\n    parent\n    component {\n      __typename\n      ... on ViewSection {\n        title\n        description\n      }\n      ... on ViewList {\n        rows\n      }\n      ... on ViewRow {\n        label\n        detail\n      }\n      ... on ViewText {\n        text\n      }\n      ... on ViewNotice {\n        level\n        text\n      }\n      ... on ViewButton {\n        label\n        action\n        style\n      }\n      ... on ViewInput {\n        value\n        field {\n          ...ExtensionField\n        }\n      }\n    }\n  }\n}\n\nfragment ExtensionSigningFields on ExtensionSigning {\n  author\n  maintainers\n  pinned\n  pinnedAt\n}\n\nfragment InstalledExtensionFields on InstalledExtension {\n  id\n  name\n  version\n  description\n  authors\n  license\n  status\n  problem\n  enabled\n  signing {\n    ...ExtensionSigningFields\n  }\n  capabilities\n  hasSettings\n  installedAt\n  updatedAt\n}\n\nfragment ExtensionPackageFields on ExtensionPackage {\n  token\n  id\n  name\n  version\n  description\n  authors\n  license\n  signing {\n    ...ExtensionSigningFields\n  }\n  installedVersion\n  asks\n  keyChanged\n}"): typeof import('./graphql').PersonFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Books($library: String!) {\n    books(library: $library) {\n      ...BookCard\n    }\n  }\n"): typeof import('./graphql').BooksDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Book($id: Int!) {\n    book(id: $id) {\n      ...BookDetail\n    }\n  }\n"): typeof import('./graphql').BookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ReadingNow {\n    readingNow {\n      ...BookCard\n    }\n    newBooks(limit: 18) {\n      library\n      books {\n        ...BookCard\n      }\n    }\n  }\n"): typeof import('./graphql').ReadingNowDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveReading($id: Int!, $position: Int!, $at: Int!) {\n    saveReading(id: $id, position: $position, at: $at) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n"): typeof import('./graphql').SaveReadingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetBookFinished($id: Int!, $finished: Boolean!) {\n    setBookFinished(id: $id, finished: $finished) {\n      id\n      reading {\n        position\n        progress\n        finished\n        updatedAt\n      }\n    }\n  }\n"): typeof import('./graphql').SetBookFinishedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefreshBook($id: Int!) {\n    refreshBook(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').RefreshBookDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query BookQuotes($id: Int!) {\n    book(id: $id) {\n      id\n      quotes {\n        ...QuoteMark\n      }\n    }\n  }\n"): typeof import('./graphql').BookQuotesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateQuote($input: NewQuote!) {\n    createQuote(input: $input) {\n      ...QuoteMark\n    }\n  }\n"): typeof import('./graphql').CreateQuoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateQuote($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').UpdateQuoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ShareQuote($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      id\n    }\n  }\n"): typeof import('./graphql').ShareQuoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteQuote($id: Int!) {\n    deleteClip(id: $id)\n  }\n"): typeof import('./graphql').DeleteQuoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation HideQuote($id: Int!) {\n    hideClip(id: $id)\n  }\n"): typeof import('./graphql').HideQuoteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddMediaDownload($input: AddMediaDownloadInput!) {\n    addMediaDownload(input: $input) {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').AddMediaDownloadDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ColorSchemes {\n    colorSchemes {\n      ...SchemeFields\n    }\n  }\n"): typeof import('./graphql').ColorSchemesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AppearanceSettings {\n    appearanceSettings {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n      mediaTint\n    }\n  }\n"): typeof import('./graphql').AppearanceSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ServerAppearance {\n    serverAppearance {\n      colors {\n        mode\n        single\n        light\n        dark\n      }\n      style\n    }\n  }\n"): typeof import('./graphql').ServerAppearanceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetAppearance($input: AppearanceSettingsInput!) {\n    setAppearance(input: $input) {\n      mode\n    }\n  }\n"): typeof import('./graphql').SetAppearanceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetServerAppearance($input: ServerAppearanceInput!) {\n    setServerAppearance(input: $input) {\n      style\n    }\n  }\n"): typeof import('./graphql').SetServerAppearanceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveScheme($id: String, $input: SchemeInput!) {\n    saveScheme(id: $id, input: $input) {\n      ...SchemeFields\n    }\n  }\n"): typeof import('./graphql').SaveSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ForkScheme($id: String!) {\n    forkScheme(id: $id) {\n      ...SchemeFields\n    }\n  }\n"): typeof import('./graphql').ForkSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ImportScheme($code: String!, $name: String) {\n    importScheme(code: $code, name: $name) {\n      ...SchemeFields\n    }\n  }\n"): typeof import('./graphql').ImportSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteScheme($id: String!) {\n    deleteScheme(id: $id)\n  }\n"): typeof import('./graphql').DeleteSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PublishScheme($id: String!, $published: Boolean!) {\n    publishScheme(id: $id, published: $published) {\n      id\n    }\n  }\n"): typeof import('./graphql').PublishSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DecodeScheme($code: String!) {\n    decodeScheme(code: $code) {\n      name\n      code\n      palette {\n        tokens {\n          name\n          value\n        }\n        warnings {\n          foreground\n          background\n          ratio\n          minimum\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').DecodeSchemeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetTitleArtwork($id: Int!, $kind: TitleArtwork!, $image: Upload) {\n    setTitleArtwork(id: $id, kind: $kind, image: $image) {\n      id\n    }\n  }\n"): typeof import('./graphql').SetTitleArtworkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetVideoArtwork($videoId: Int!, $image: Upload) {\n    setVideoArtwork(videoId: $videoId, image: $image) {\n      id\n    }\n  }\n"): typeof import('./graphql').SetVideoArtworkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetAvatar($image: Upload!, $userId: Int) {\n    setAvatar(image: $image, userId: $userId) {\n      id\n      avatar\n    }\n  }\n"): typeof import('./graphql').SetAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveAvatar($userId: Int) {\n    removeAvatar(userId: $userId) {\n      id\n      avatar\n    }\n  }\n"): typeof import('./graphql').RemoveAvatarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ClipStorage {\n    clipStorage {\n      usage {\n        user {\n          ...Person\n        }\n        bytes\n        rendered\n        clips\n        storage\n        limit\n      }\n      publicClips {\n        ...ClipFields\n      }\n      bytes\n      dir\n    }\n  }\n"): typeof import('./graphql').ClipStorageDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveClipsConfig($clips: ClipsConfigInput!) {\n    updateSettings(patch: { clips: $clips }) {\n      clips {\n        enabled\n      }\n    }\n  }\n"): typeof import('./graphql').SaveClipsConfigDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DropClipRenders {\n    dropClipRenders\n  }\n"): typeof import('./graphql').DropClipRendersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnpublishClip($id: Int!) {\n    updateClip(id: $id, input: { public: false }) {\n      id\n    }\n  }\n"): typeof import('./graphql').UnpublishClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AdminDeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n"): typeof import('./graphql').AdminDeleteClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddSeries($input: NewSeries!) {\n    addSeries(input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').AddSeriesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AiredEpisodes($provider: Provider!, $id: String!) {\n    airedEpisodes(provider: $provider, id: $id)\n  }\n"): typeof import('./graphql').AiredEpisodesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateRequest($input: NewRequest!) {\n    createRequest(input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').CreateRequestDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveSection($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n"): typeof import('./graphql').SaveSectionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SettingsEngine {\n    downloadEngine {\n      downloadPath\n      killSwitch\n    }\n  }\n"): typeof import('./graphql').SettingsEngineDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddSource($input: SourceInput!) {\n    addSource(input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').AddSourceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSource($name: String!, $input: SourceInput!) {\n    updateSource(name: $name, input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').UpdateSourceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveSource($name: String!) {\n    removeSource(name: $name) {\n      raw\n    }\n  }\n"): typeof import('./graphql').RemoveSourceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DetectSource($url: String!, $apiKey: String) {\n    detectSource(url: $url, apiKey: $apiKey) {\n      kind\n      url\n      feed\n      name\n      searchable\n      sample {\n        link\n        title\n        size\n        seeders\n        published\n      }\n    }\n  }\n"): typeof import('./graphql').DetectSourceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddProfile($input: ProfileInput!) {\n    addProfile(input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').AddProfileDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateProfile($name: String!, $input: ProfileInput!) {\n    updateProfile(name: $name, input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').UpdateProfileDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveProfile($name: String!) {\n    removeProfile(name: $name) {\n      raw\n    }\n  }\n"): typeof import('./graphql').RemoveProfileDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RenameSuggestions {\n    renameSuggestions {\n      id\n      library\n      managed\n      root\n      src\n      dst\n      reason\n      confidence\n    }\n  }\n"): typeof import('./graphql').RenameSuggestionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query FileHistory {\n    fileHistory {\n      batch\n      label\n      at\n      count\n      undone\n      operations {\n        kind\n        src\n        dst\n      }\n    }\n  }\n"): typeof import('./graphql').FileHistoryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefreshRenameSuggestions {\n    refreshRenameSuggestions\n  }\n"): typeof import('./graphql').RefreshRenameSuggestionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PreviewRenames($ids: [Int!]!) {\n    previewRenames(ids: $ids) {\n      token\n      renames {\n        id\n        moves {\n          src\n          dst\n        }\n        problems\n      }\n    }\n  }\n"): typeof import('./graphql').PreviewRenamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ApplyRenames($ids: [Int!]!, $previewToken: String!) {\n    applyRenames(ids: $ids, previewToken: $previewToken) {\n      renamed\n      problems\n    }\n  }\n"): typeof import('./graphql').ApplyRenamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DismissRenames($ids: [Int!]!) {\n    dismissRenames(ids: $ids)\n  }\n"): typeof import('./graphql').DismissRenamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UndoFileChanges($batch: String!) {\n    undoFileChanges(batch: $batch) {\n      undone\n      problems\n    }\n  }\n"): typeof import('./graphql').UndoFileChangesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ExtensionContributions {\n    extensionContributions {\n      settingsPages {\n        extension\n        extensionName\n      }\n      userSections {\n        extension\n        extensionName\n      }\n    }\n  }\n"): typeof import('./graphql').ExtensionContributionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ExtensionView($extension: String!) {\n    extensionView(extension: $extension) {\n      ...ExtensionViewFields\n    }\n  }\n"): typeof import('./graphql').ExtensionViewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ExtensionAction($extension: String!, $action: String!, $values: JSON!) {\n    extensionAction(extension: $extension, action: $action, values: $values) {\n      kind\n      to\n      message\n      view {\n        ...ExtensionViewFields\n      }\n    }\n  }\n"): typeof import('./graphql').ExtensionActionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ExtensionSettings($extension: String!) {\n    extensionSettings(extension: $extension) {\n      ...ExtensionSettingsPage\n    }\n  }\n"): typeof import('./graphql').ExtensionSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveExtensionSettings($extension: String!, $values: JSON!) {\n    saveExtensionSettings(extension: $extension, values: $values) {\n      ...ExtensionSettingsPage\n    }\n  }\n"): typeof import('./graphql').SaveExtensionSettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ExtensionSettingsPage on ExtensionSettings {\n    extension\n    extensionName\n    fields {\n      ...ExtensionField\n    }\n    values\n    secrets {\n      name\n      state\n    }\n  }\n"): typeof import('./graphql').ExtensionSettingsPageFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query NotificationChannels {\n    notificationChannels {\n      ...ChannelFields\n    }\n  }\n"): typeof import('./graphql').NotificationChannelsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveNotificationChannel($extension: String!, $recipient: JSON!, $kinds: [NotificationKind!]) {\n    saveNotificationChannel(extension: $extension, recipient: $recipient, kinds: $kinds) {\n      ...ChannelFields\n    }\n  }\n"): typeof import('./graphql').SaveNotificationChannelDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveNotificationChannel($extension: String!) {\n    removeNotificationChannel(extension: $extension)\n  }\n"): typeof import('./graphql').RemoveNotificationChannelDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment ChannelFields on NotificationChannel {\n    extension\n    extensionName\n    on\n    recipient\n    kinds\n    form {\n      ...ExtensionField\n    }\n  }\n"): typeof import('./graphql').ChannelFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Invites {\n    invites {\n      id\n      label\n      createdBy\n      expiresAt\n      maxUses\n      uses\n      revoked\n      scope {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n"): typeof import('./graphql').InvitesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateInvite($label: String!, $maxUses: Int!, $expiresInHours: Int!, $email: String, $scope: PermissionOverridesInput) {\n    createInvite(label: $label, maxUses: $maxUses, expiresInHours: $expiresInHours, email: $email, scope: $scope) {\n      link\n    }\n  }\n"): typeof import('./graphql').CreateInviteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RevokeInvite($id: Int!) {\n    revokeInvite(id: $id)\n  }\n"): typeof import('./graphql').RevokeInviteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SignInProfiles {\n    signInProfiles {\n      key\n      avatar\n      passkey\n    }\n  }\n"): typeof import('./graphql').SignInProfilesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Setup($username: String!, $password: String!) {\n    setup(username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').SetupDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SignIn($username: String, $profile: String, $password: String!) {\n    signIn(username: $username, profile: $profile, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').SignInDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartPasskeySignIn($username: String, $profile: String) {\n    startPasskeySignIn(username: $username, profile: $profile) {\n      challenge\n      options\n    }\n  }\n"): typeof import('./graphql').StartPasskeySignInDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation FinishPasskeySignIn($challenge: String!, $credential: JSON!) {\n    finishPasskeySignIn(challenge: $challenge, credential: $credential) {\n      user {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').FinishPasskeySignInDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query InstalledExtensions {\n    installedExtensions {\n      ...InstalledExtensionFields\n    }\n    keptExtensionData\n  }\n"): typeof import('./graphql').InstalledExtensionsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query InstalledExtension($extension: String!) {\n    installedExtension(extension: $extension) {\n      ...InstalledExtensionFields\n      logs(limit: 200) {\n        id\n        at\n        level\n        message\n      }\n      failedCalls {\n        id\n        kind\n        summary\n        attempts\n        error\n        failedAt\n      }\n    }\n  }\n"): typeof import('./graphql').InstalledExtensionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation InspectExtension($file: Upload, $url: String) {\n    inspectExtension(file: $file, url: $url) {\n      ...ExtensionPackageFields\n    }\n  }\n"): typeof import('./graphql').InspectExtensionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation InstallExtension($token: String!, $trustNewKey: Boolean!) {\n    installExtension(token: $token, trustNewKey: $trustNewKey) {\n      ...InstalledExtensionFields\n    }\n  }\n"): typeof import('./graphql').InstallExtensionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UninstallExtension($extension: String!, $removeData: Boolean!) {\n    uninstallExtension(extension: $extension, removeData: $removeData)\n  }\n"): typeof import('./graphql').UninstallExtensionDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveExtensionData($extension: String!) {\n    removeExtensionData(extension: $extension)\n  }\n"): typeof import('./graphql').RemoveExtensionDataDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetExtensionEnabled($extension: String!, $enabled: Boolean!) {\n    setExtensionEnabled(extension: $extension, enabled: $enabled) {\n      ...InstalledExtensionFields\n    }\n  }\n"): typeof import('./graphql').SetExtensionEnabledDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RetryExtensionCall($extension: String!, $call: Int!) {\n    retryExtensionCall(extension: $extension, call: $call)\n  }\n"): typeof import('./graphql').RetryExtensionCallDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PinExtensionKey($extension: String!, $key: String!) {\n    pinExtensionKey(extension: $extension, key: $key) {\n      ...InstalledExtensionFields\n    }\n  }\n"): typeof import('./graphql').PinExtensionKeyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnpinExtensionKey($extension: String!) {\n    unpinExtensionKey(extension: $extension) {\n      ...InstalledExtensionFields\n    }\n  }\n"): typeof import('./graphql').UnpinExtensionKeyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveMusicConfig($music: MusicConfigInput!) {\n    updateSettings(patch: { music: $music }) {\n      music {\n        onlineLyrics\n      }\n    }\n  }\n"): typeof import('./graphql').SaveMusicConfigDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AppPasswords {\n    appPasswords {\n      id\n      name\n      createdAt\n      lastUsed\n      client\n    }\n  }\n"): typeof import('./graphql').AppPasswordsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateAppPassword($name: String!) {\n    createAppPassword(name: $name) {\n      secret\n      password {\n        id\n        name\n      }\n    }\n  }\n"): typeof import('./graphql').CreateAppPasswordDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteAppPassword($id: Int!) {\n    deleteAppPassword(id: $id)\n  }\n"): typeof import('./graphql').DeleteAppPasswordDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Users {\n    users {\n      ...Viewer\n      createdAt\n      lastSeen\n      overrides {\n        allLibraries\n        libraries\n        request\n        autoApprove\n        requestLimit\n        manageRequests\n        manageShows\n        downloads\n        editMetadata\n        watchTogether\n        shareLinks\n        clip\n        clipMaxLength\n        clipLimit\n        clipStorage\n        clipLinks\n        offlineDownloads\n        invite\n        inviteLimit\n        manageExtensions\n      }\n    }\n  }\n"): typeof import('./graphql').UsersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetPermissionDefaults($permissions: PermissionsInput!) {\n    setPermissionDefaults(permissions: $permissions) {\n      ...PermissionsFields\n    }\n  }\n"): typeof import('./graphql').SetPermissionDefaultsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateUser($id: Int!, $input: UserPatch!) {\n    updateUser(id: $id, input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').UpdateUserDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteUser($id: Int!) {\n    deleteUser(id: $id)\n  }\n"): typeof import('./graphql').DeleteUserDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateUser($input: NewUser!) {\n    createUser(input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').CreateUserDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PermissionDefaults {\n    permissionDefaults {\n      ...PermissionsFields\n    }\n  }\n"): typeof import('./graphql').PermissionDefaultsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query TitleSeries($id: Int!) {\n    title(id: $id) {\n      series {\n        ...SeriesFields\n      }\n    }\n  }\n"): typeof import('./graphql').TitleSeriesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query TitleSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').TitleScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ManageTitle($titleId: Int!) {\n    manageTitle(titleId: $titleId) {\n      id\n    }\n  }\n"): typeof import('./graphql').ManageTitleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateSeries($id: Int!, $patch: SeriesPatch!) {\n    updateSeries(id: $id, patch: $patch) {\n      ...SeriesFields\n    }\n  }\n"): typeof import('./graphql').UpdateSeriesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefreshSeriesSchedule($id: Int!) {\n    refreshSeriesSchedule(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').RefreshSeriesScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveSeries($id: Int!) {\n    removeSeries(id: $id)\n  }\n"): typeof import('./graphql').RemoveSeriesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query NamingPreview($id: Int!, $file: String!) {\n    series(id: $id) {\n      namingPreview(file: $file) {\n        samples\n        error\n      }\n    }\n  }\n"): typeof import('./graphql').NamingPreviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Transfers {\n    downloadEngine {\n      downloadRate\n      killSwitch\n    }\n    downloads {\n      id\n      state\n      size\n      live {\n        done\n      }\n    }\n  }\n"): typeof import('./graphql').TransfersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SignOut {\n    signOut\n  }\n"): typeof import('./graphql').SignOutDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Search($query: String!) {\n    musicSearch(query: $query, limit: 5) {\n      artists {\n        id\n        name\n        cover\n        albumCount\n      }\n      albums {\n        id\n        name\n        artist\n        cover\n        year\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n    search(query: $query) {\n      titles {\n        ...Card\n      }\n      videos {\n        id\n        label\n        name\n        title {\n          name\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SearchDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RecentTitles($ids: [Int!]!) {\n    titles(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').RecentTitlesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query DownloadStates {\n    downloads {\n      id\n      state\n    }\n  }\n"): typeof import('./graphql').DownloadStatesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation PauseDownloads($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').PauseDownloadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ResumeDownloads($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').ResumeDownloadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Releases($seriesId: Int!, $season: Int!, $episodes: [Int!]!, $query: String) {\n    series(id: $seriesId) {\n      releases(season: $season, episodes: $episodes, query: $query) {\n        ...ReleaseCandidateFields\n      }\n    }\n  }\n"): typeof import('./graphql').ReleasesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation GrabRelease($release: ReleaseInput!, $seriesId: Int, $episodes: [EpisodeNumberInput!]!) {\n    grabRelease(release: $release, seriesId: $seriesId, episodes: $episodes) {\n      id\n    }\n  }\n"): typeof import('./graphql').GrabReleaseDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteDownloaded($seriesId: Int!, $season: Int) {\n    deleteDownloaded(seriesId: $seriesId, season: $season) {\n      undone\n      problems\n    }\n  }\n"): typeof import('./graphql').DeleteDownloadedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation LookForAgain($seriesId: Int!, $season: Int, $episode: Int) {\n    lookForAgain(seriesId: $seriesId, season: $season, episode: $episode)\n  }\n"): typeof import('./graphql').LookForAgainDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Libraries {\n    libraries {\n      name\n      kind\n      showCount\n      movieCount\n      albumCount\n      trackCount\n      bookCount\n    }\n  }\n"): typeof import('./graphql').LibrariesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Settings {\n    settings {\n      ...SettingsFields\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n"): typeof import('./graphql').SettingsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment SchemeFields on ColorScheme {\n    id\n    name\n    builtIn\n    published\n    editable\n    code\n    shareCode\n    forkedFrom {\n      id\n      name\n    }\n    palette {\n      seeds {\n        name\n        value\n      }\n      overrides {\n        name\n        value\n      }\n      tokens {\n        name\n        value\n      }\n      warnings {\n        foreground\n        background\n        ratio\n        minimum\n      }\n    }\n  }\n"): typeof import('./graphql').SchemeFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Appearance {\n    appearance {\n      mode\n      style\n      mediaTint\n      light {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n      dark {\n        id\n        palette {\n          tokens {\n            name\n            value\n          }\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').AppearanceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Clip($id: Int!) {\n    clip(id: $id) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').ClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RenderingClips {\n    clips(scope: RENDERING) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').RenderingClipsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Status {\n    server {\n      setupRequired\n      clips\n      subtitles\n      downloads\n      sources\n      smtp\n      email\n      publicUrl\n    }\n    viewer {\n      ...Viewer\n    }\n  }\n"): typeof import('./graphql').StatusDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query People {\n    users {\n      ...Person\n    }\n  }\n"): typeof import('./graphql').PeopleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  fragment InboxFields on Inbox {\n    items {\n      ...NotificationFields\n    }\n    unread\n  }\n"): typeof import('./graphql').InboxFieldsFragmentDoc;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Inbox {\n    notifications {\n      ...InboxFields\n    }\n  }\n"): typeof import('./graphql').InboxDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MarkNotificationsRead($ids: [Int!]) {\n    markNotificationsRead(ids: $ids) {\n      ...InboxFields\n    }\n  }\n"): typeof import('./graphql').MarkNotificationsReadDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteNotifications($id: Int) {\n    deleteNotifications(id: $id) {\n      ...InboxFields\n    }\n  }\n"): typeof import('./graphql').DeleteNotificationsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LibraryAlbums($library: String!, $sort: AlbumSort!) {\n    albums(library: $library, sort: $sort, limit: 5000) {\n      ...AlbumCard\n    }\n  }\n"): typeof import('./graphql').LibraryAlbumsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LibraryArtists($library: String!) {\n    artists(library: $library) {\n      ...ArtistCard\n    }\n  }\n"): typeof import('./graphql').LibraryArtistsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LibrarySongs($library: String!, $query: String!) {\n    songs(library: $library, query: $query, limit: 300) {\n      ...MusicTrack\n    }\n  }\n"): typeof import('./graphql').LibrarySongsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Playlists {\n    playlists {\n      ...PlaylistCard\n    }\n  }\n"): typeof import('./graphql').PlaylistsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PlayQueue {\n    playQueue {\n      tracks {\n        ...MusicTrack\n      }\n      current\n      position\n      shuffled\n      repeat\n      changedBy\n      updatedAt\n    }\n  }\n"): typeof import('./graphql').PlayQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Track($id: Int!) {\n    track(id: $id) {\n      ...MusicTrack\n    }\n  }\n"): typeof import('./graphql').TrackDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SavePlayQueue($input: QueueInput!) {\n    savePlayQueue(input: $input) {\n      updatedAt\n    }\n  }\n"): typeof import('./graphql').SavePlayQueueDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MeasureLoudness($trackId: Int!) {\n    measureLoudness(trackId: $trackId) {\n      ...MusicTrack\n    }\n  }\n"): typeof import('./graphql').MeasureLoudnessDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Played($trackId: Int!) {\n    played(trackId: $trackId)\n  }\n"): typeof import('./graphql').PlayedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation NowPlaying($trackId: Int, $position: Float!, $paused: Boolean!) {\n    nowPlaying(trackId: $trackId, position: $position, paused: $paused)\n  }\n"): typeof import('./graphql').NowPlayingDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Star($kind: MusicKind!, $id: Int!, $starred: Boolean!) {\n    star(kind: $kind, id: $id, starred: $starred)\n  }\n"): typeof import('./graphql').StarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Lyrics($trackId: Int!) {\n    lyrics(trackId: $trackId) {\n      synced\n      source\n      lines {\n        start\n        text\n      }\n    }\n  }\n"): typeof import('./graphql').LyricsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SimilarTracks($trackId: Int!, $exclude: [Int!]!) {\n    similarTracks(trackId: $trackId, count: 25, exclude: $exclude) {\n      ...MusicTrack\n    }\n  }\n"): typeof import('./graphql').SimilarTracksDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AlbumTracks($id: Int!) {\n    album(id: $id) {\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n"): typeof import('./graphql').AlbumTracksDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PlaylistNames {\n    playlists {\n      id\n      name\n      mine\n    }\n  }\n"): typeof import('./graphql').PlaylistNamesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddToPlaylist($id: Int!, $tracks: [Int!]!) {\n    addToPlaylist(id: $id, tracks: $tracks) {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').AddToPlaylistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreatePlaylist($name: String!, $tracks: [Int!]!) {\n    createPlaylist(name: $name, tracks: $tracks) {\n      id\n      name\n    }\n  }\n"): typeof import('./graphql').CreatePlaylistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartListenRoom($input: NewListenRoom!) {\n    startListenRoom(input: $input) {\n      code\n    }\n  }\n"): typeof import('./graphql').StartListenRoomDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ClipAllowance {\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n"): typeof import('./graphql').ClipAllowanceDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').UpdateClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').ShareClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation CreateClip($input: NewClip!) {\n    createClip(input: $input) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').CreateClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Playback($id: Int!) {\n    video(id: $id) {\n      ...Playback\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n"): typeof import('./graphql').PlaybackDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query RoomPlayback($code: String!, $id: Int!) {\n    room(code: $code) {\n      video(id: $id) {\n        ...Playback\n      }\n    }\n    server {\n      transcoding {\n        ...TranscodingFields\n      }\n    }\n  }\n"): typeof import('./graphql').RoomPlaybackDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveProgress($videoId: Int!, $position: Float!, $duration: Float!) {\n    saveProgress(videoId: $videoId, position: $position, duration: $duration) {\n      id\n    }\n  }\n"): typeof import('./graphql').SaveProgressDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation TakeScreenshot($input: NewScreenshot!) {\n    takeScreenshot(input: $input) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').TakeScreenshotDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n"): typeof import('./graphql').StartRoomDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PlayerSchedule($id: Int!) {\n    title(id: $id) {\n      series {\n        id\n        monitor\n        status\n        next {\n          ...SeriesEpisodeFields\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').PlayerScheduleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PlayerOverview($id: Int!, $videoId: Int!) {\n    title(id: $id) {\n      overview\n    }\n    video(id: $videoId) {\n      overview\n    }\n  }\n"): typeof import('./graphql').PlayerOverviewDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Room($code: String!) {\n    room(code: $code) {\n      code\n      signedIn\n      isHost\n      canShare\n      canInvite\n      title {\n        id\n        name\n        backdrop\n      }\n    }\n  }\n"): typeof import('./graphql').RoomDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  subscription Events {\n    events {\n      __typename\n      ... on ConfigChanged {\n        error\n      }\n      ... on ScanFinished {\n        library\n      }\n      ... on LibraryChanged {\n        library\n      }\n      ... on MetadataChanged {\n        titleId\n        status\n      }\n      ... on ListChanged {\n        list\n      }\n      ... on SeriesChanged {\n        seriesId\n      }\n      ... on EpisodesImported {\n        library\n      }\n      ... on NotificationReceived {\n        notification {\n          ...NotificationFields\n        }\n      }\n      ... on ClipChanged {\n        clipId\n        state\n        progress\n      }\n      ... on QueueChanged {\n        by\n      }\n      ... on PlaybackChanged {\n        client\n        trackId\n        position\n        paused\n      }\n      ... on ExtensionViewChanged {\n        extension\n      }\n    }\n  }\n"): typeof import('./graphql').EventsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Album($id: Int!) {\n    album(id: $id) {\n      ...AlbumCard\n      coverTint\n      library\n      releaseDate\n      originalDate\n      genres\n      releaseTypes\n      labels\n      discTitles {\n        disc\n        title\n      }\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n"): typeof import('./graphql').AlbumDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MoreByArtist($id: Int!) {\n    artist(id: $id) {\n      albums {\n        ...AlbumCard\n      }\n    }\n  }\n"): typeof import('./graphql').MoreByArtistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Artist($id: Int!) {\n    artist(id: $id) {\n      ...ArtistCard\n      coverTint\n      albums {\n        ...AlbumCard\n        releaseTypes\n      }\n      appearsOn {\n        ...AlbumCard\n      }\n      topTracks(count: 200) {\n        ...MusicTrack\n      }\n    }\n  }\n"): typeof import('./graphql').ArtistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Calendar($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n"): typeof import('./graphql').CalendarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Clips($scope: ClipScope!, $kind: ClipKind, $book: Int) {\n    clips(scope: $scope, kind: $kind, book: $book) {\n      ...ClipFields\n    }\n    clipAllowance {\n      ...ClipAllowanceFields\n    }\n  }\n"): typeof import('./graphql').ClipsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RenderClip($id: Int!) {\n    renderClip(id: $id) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').RenderClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ClipsUpdateClip($id: Int!, $input: ClipPatch!) {\n    updateClip(id: $id, input: $input) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').ClipsUpdateClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ClipsShareClip($id: Int!, $users: [Int!]!) {\n    shareClip(id: $id, users: $users) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').ClipsShareClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnshareClip($id: Int!, $userId: Int!) {\n    unshareClip(id: $id, userId: $userId) {\n      ...ClipFields\n    }\n  }\n"): typeof import('./graphql').UnshareClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteClip($id: Int!) {\n    deleteClip(id: $id)\n  }\n"): typeof import('./graphql').DeleteClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation HideClip($id: Int!) {\n    hideClip(id: $id)\n  }\n"): typeof import('./graphql').HideClipDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AddMedia($query: String, $kind: AddMediaKind, $source: String) {\n    addMedia(query: $query, kind: $kind, source: $source) {\n      hasSources\n      sources\n      errors\n      libraries {\n        name\n        kind\n        managed\n      }\n      recommendations {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      shows {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      movies {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      books {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n      music {\n        id\n        kind\n        title\n        rawTitle\n        subtitle\n        year\n        poster\n        overview\n        genres\n        format\n        source\n        size\n        seeders\n        leechers\n        published\n        page\n        link\n        infoHash\n        because\n        inLibrary\n        downloading\n      }\n    }\n  }\n"): typeof import('./graphql').AddMediaDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Downloads {\n    downloads {\n      ...DownloadFields\n    }\n  }\n"): typeof import('./graphql').DownloadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Engine {\n    downloadEngine {\n      ...EngineFields\n    }\n  }\n"): typeof import('./graphql').EngineDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DownloadsPause($ids: [Int!]!) {\n    pauseDownloads(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').DownloadsPauseDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DownloadsResume($ids: [Int!]!) {\n    resumeDownloads(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').DownloadsResumeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DownloadsRecheck($ids: [Int!]!) {\n    recheckDownloads(ids: $ids) {\n      id\n    }\n  }\n"): typeof import('./graphql').DownloadsRecheckDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ImportDownload($id: Int!) {\n    importDownload(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').ImportDownloadDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveDownloads($ids: [Int!]!, $deleteFiles: Boolean!) {\n    removeDownloads(ids: $ids, deleteFiles: $deleteFiles)\n  }\n"): typeof import('./graphql').RemoveDownloadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Home {\n    home {\n      continueWatching {\n        position\n        upNext\n        newEpisode\n        watchedAt\n        video {\n          id\n          label\n          name\n          still\n          duration\n          title {\n            id\n            name\n            poster\n            backdrop\n            posterTint\n            backdropTint\n          }\n        }\n      }\n      recentlyAdded {\n        library\n        titles {\n          ...Card\n        }\n      }\n      popularHere {\n        people\n        title {\n          ...Card\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').HomeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ComingUp($from: Int!, $to: Int!) {\n    calendar(from: $from, to: $to) {\n      ...CalendarEntryFields\n    }\n  }\n"): typeof import('./graphql').ComingUpDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MusicHome {\n    musicHome {\n      recentlyPlayed {\n        ...AlbumCard\n      }\n      recentlyAdded {\n        ...AlbumCard\n      }\n    }\n  }\n"): typeof import('./graphql').MusicHomeDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Invite($token: String!) {\n    invite(token: $token) {\n      expiresAt\n      libraries\n    }\n  }\n"): typeof import('./graphql').InviteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AcceptInvite($token: String!, $username: String!, $password: String!) {\n    acceptInvite(token: $token, username: $username, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').AcceptInviteDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Library($name: String!) {\n    library(name: $name) {\n      titles {\n        ...Card\n      }\n    }\n  }\n"): typeof import('./graphql').LibraryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query AccountLink($code: String!) {\n    accountLink(code: $code) {\n      extensionName\n      identity\n      can\n    }\n  }\n"): typeof import('./graphql').AccountLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ConfirmAccountLink($code: String!) {\n    confirmAccountLink(code: $code) {\n      extension\n    }\n  }\n"): typeof import('./graphql').ConfirmAccountLinkDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query ListenRoom($code: String!) {\n    listenRoom(code: $code) {\n      code\n      hostName\n      signedIn\n      isHost\n      canShare\n      canInvite\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n"): typeof import('./graphql').ListenRoomDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Playlist($id: Int!) {\n    playlist(id: $id) {\n      ...PlaylistCard\n      tracks {\n        ...MusicTrack\n      }\n    }\n  }\n"): typeof import('./graphql').PlaylistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdatePlaylist($id: Int!, $input: PlaylistInput!) {\n    updatePlaylist(id: $id, input: $input) {\n      id\n    }\n  }\n"): typeof import('./graphql').UpdatePlaylistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeletePlaylist($id: Int!) {\n    deletePlaylist(id: $id)\n  }\n"): typeof import('./graphql').DeletePlaylistDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Requests {\n    requests {\n      id\n      user {\n        ...Person\n      }\n      name\n      kind\n      year\n      poster\n      library\n      state\n      title {\n        id\n      }\n      note\n      createdAt\n      have\n      aired\n    }\n  }\n"): typeof import('./graphql').RequestsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ApproveRequest($id: Int!) {\n    approveRequest(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').ApproveRequestDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeclineRequest($id: Int!) {\n    declineRequest(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').DeclineRequestDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeleteRequest($id: Int!) {\n    deleteRequest(id: $id)\n  }\n"): typeof import('./graphql').DeleteRequestDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query PasswordReset($token: String!) {\n    passwordReset(token: $token)\n  }\n"): typeof import('./graphql').PasswordResetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RequestPasswordReset($who: String!) {\n    requestPasswordReset(who: $who)\n  }\n"): typeof import('./graphql').RequestPasswordResetDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ResetPassword($token: String!, $password: String!) {\n    resetPassword(token: $token, password: $password) {\n      user {\n        id\n      }\n    }\n  }\n"): typeof import('./graphql').ResetPasswordDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation Scan($library: String) {\n    scan(library: $library)\n  }\n"): typeof import('./graphql').ScanDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation AddLibrary($input: LibraryInput!) {\n    addLibrary(input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').AddLibraryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UpdateLibrary($name: String!, $input: LibraryInput!) {\n    updateLibrary(name: $name, input: $input) {\n      raw\n    }\n  }\n"): typeof import('./graphql').UpdateLibraryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RemoveLibrary($name: String!) {\n    removeLibrary(name: $name) {\n      raw\n    }\n  }\n"): typeof import('./graphql').RemoveLibraryDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Folders($path: String) {\n    folders(path: $path) {\n      path\n      parent\n      home\n      folders {\n        name\n        path\n      }\n    }\n  }\n"): typeof import('./graphql').FoldersDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SaveServer($patch: ConfigPatch!) {\n    updateSettings(patch: $patch) {\n      raw\n    }\n  }\n"): typeof import('./graphql').SaveServerDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Passkeys {\n    viewer {\n      passkeys {\n        id\n        name\n        createdAt\n        lastUsed\n      }\n    }\n  }\n"): typeof import('./graphql').PasskeysDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartPasskeyRegistration($name: String) {\n    startPasskeyRegistration(name: $name) {\n      challenge\n      options\n    }\n  }\n"): typeof import('./graphql').StartPasskeyRegistrationDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation FinishPasskeyRegistration($challenge: String!, $credential: JSON!) {\n    finishPasskeyRegistration(challenge: $challenge, credential: $credential) {\n      id\n    }\n  }\n"): typeof import('./graphql').FinishPasskeyRegistrationDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DeletePasskey($id: Int!) {\n    deletePasskey(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').DeletePasskeyDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query LinkedAccounts {\n    linkedAccounts {\n      extension\n      extensionName\n      identity\n      linkedAt\n    }\n  }\n"): typeof import('./graphql').LinkedAccountsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation UnlinkAccount($extension: String!) {\n    unlinkAccount(extension: $extension)\n  }\n"): typeof import('./graphql').UnlinkAccountDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ChangePassword($current: String!, $new: String!) {\n    changePassword(current: $current, new: $new)\n  }\n"): typeof import('./graphql').ChangePasswordDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MyEmail {\n    viewer {\n      email\n    }\n  }\n"): typeof import('./graphql').MyEmailDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetEmail($email: String, $password: String!) {\n    setEmail(email: $email, password: $password)\n  }\n"): typeof import('./graphql').SetEmailDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SendTestEmail($to: String!) {\n    sendTestEmail(to: $to)\n  }\n"): typeof import('./graphql').SendTestEmailDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation ReplaceConfig($text: String!) {\n    replaceConfig(text: $text) {\n      raw\n    }\n  }\n"): typeof import('./graphql').ReplaceConfigDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SkippedFiles {\n    skippedFiles {\n      library\n      path\n      reason\n    }\n  }\n"): typeof import('./graphql').SkippedFilesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Title($id: Int!) {\n    title(id: $id) {\n      ...TitleDetail\n    }\n  }\n"): typeof import('./graphql').TitleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Similar($id: Int!) {\n    title(id: $id) {\n      similar {\n        recommendations {\n          ...DiscoverResultFields\n        }\n        alsoWatched {\n          ...Card\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').SimilarDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query MatchCandidates($id: Int!, $query: String, $provider: Provider) {\n    title(id: $id) {\n      matchCandidates(query: $query, provider: $provider) {\n        query\n        results {\n          provider\n          id\n          name\n          year\n          poster\n          overview\n        }\n      }\n    }\n  }\n"): typeof import('./graphql').MatchCandidatesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query TitleDownloads {\n    downloads {\n      id\n      state\n      seriesId\n      episodes {\n        season\n        episode\n      }\n      live {\n        stage\n        progress\n        downloadRate\n        eta\n      }\n    }\n  }\n"): typeof import('./graphql').TitleDownloadsDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetWatched($videoIds: [Int!]!, $watched: Boolean!) {\n    setWatched(videoIds: $videoIds, watched: $watched) {\n      id\n    }\n  }\n"): typeof import('./graphql').SetWatchedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation SetTitleWatched($id: Int!, $watched: Boolean!) {\n    setTitleWatched(id: $id, watched: $watched) {\n      id\n    }\n  }\n"): typeof import('./graphql').SetTitleWatchedDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation RefreshTitle($id: Int!) {\n    refreshTitle(id: $id) {\n      id\n    }\n  }\n"): typeof import('./graphql').RefreshTitleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation StartTitleRoom($input: NewRoom!) {\n    startRoom(input: $input) {\n      code\n    }\n  }\n"): typeof import('./graphql').StartTitleRoomDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation MatchTitle($id: Int!, $provider: Provider!, $providerId: String!) {\n    matchTitle(id: $id, provider: $provider, providerId: $providerId) {\n      id\n    }\n  }\n"): typeof import('./graphql').MatchTitleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query SearchSubtitles($videoId: Int!, $languages: [String!], $query: String) {\n    searchSubtitles(videoId: $videoId, languages: $languages, query: $query) {\n      fileId\n      fileName\n      language\n      release\n      fps\n      downloadCount\n      hearingImpaired\n      foreignPartsOnly\n      aiTranslated\n      machineTranslated\n      fromTrusted\n      moviehashMatch\n      uploader\n    }\n  }\n"): typeof import('./graphql').SearchSubtitlesDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  mutation DownloadSubtitle($input: DownloadSubtitleInput!) {\n    downloadSubtitle(input: $input) {\n      filename\n      remaining\n      resetTime\n    }\n  }\n"): typeof import('./graphql').DownloadSubtitleDocument;
/**
 * The graphql function is used to parse GraphQL queries into a document that can be used by GraphQL clients.
 */
export function graphql(source: "\n  query Wanted {\n    wanted {\n      seriesId\n      title {\n        id\n        poster\n        backdrop\n      }\n      show\n      season\n      episode\n      name\n      airAt\n      aired\n      state\n      attempts\n      searchedAt\n      nextSearch\n    }\n  }\n"): typeof import('./graphql').WantedDocument;


export function graphql(source: string) {
  return (documents as any)[source] ?? {};
}
