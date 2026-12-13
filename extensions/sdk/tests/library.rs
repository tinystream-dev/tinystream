// SPDX-License-Identifier: MPL-2.0

use cobia_sdk::library::{self, ItemKind, LibraryKind, Provider};
use cobia_sdk::metadata::{self, Title};
use cobia_sdk::testing::TestHost;
use cobia_sdk::{Extension, Result, export};

struct Reader;

#[export]
impl Extension for Reader {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Reader)
    }
}

fn title(id: &str, name: &str) -> Title {
    Title { provider: Provider::Anilist, id: id.into(), name: name.into(), year: None, overview: None, poster: None }
}

#[cobia_sdk::test]
async fn reads_libraries_and_items() -> Result<()> {
    let host = TestHost::<Reader>::new();
    host.add_library("Anime", LibraryKind::Video, Some(Provider::Anilist));
    host.add_library("Music", LibraryKind::Music, None);
    let frieren = host.add_item("Anime", ItemKind::Show, "Frieren");
    host.add_item("Anime", ItemKind::Movie, "Perfect Blue");

    let libraries = library::libraries().await?;
    assert_eq!(libraries.iter().map(|l| l.name.name()).collect::<Vec<_>>(), ["Anime", "Music"]);
    assert_eq!(library::item(frieren).await?.unwrap().title, "Frieren");
    assert_eq!(library::item(99).await?, None);
    assert_eq!(library::search("frie").await?.len(), 1);
    assert!(library::search_in("Music", "frie").await?.is_empty());
    Ok(())
}

#[cobia_sdk::test]
async fn finds_titles_providers_know() -> Result<()> {
    let host = TestHost::<Reader>::new();
    host.add_title("Anime", title("154587", "Frieren"));
    host.add_title("Anime", title("21", "One Piece"));

    let found = metadata::find_titles("Anime", "piece").await?;
    assert_eq!(found, [title("21", "One Piece")]);
    assert!(metadata::find_titles("Films", "piece").await?.is_empty());
    Ok(())
}
