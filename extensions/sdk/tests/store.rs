// SPDX-License-Identifier: MPL-2.0

use serde::{Deserialize, Serialize};
use tinystream::testing::TestHost;
use tinystream::{Extension, Result, export, store};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Seen {
    starts: u32,
}

struct Counter;

#[export]
impl Extension for Counter {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        let seen = store::get::<Seen>("seen").await?.unwrap_or(Seen { starts: 0 });
        store::set("seen", &Seen { starts: seen.starts + 1 }).await?;
        Ok(Counter)
    }
}

#[tinystream::test]
async fn keeps_values_across_restarts() -> Result<()> {
    let host = TestHost::<Counter>::new();
    host.start(()).await?;
    host.start(()).await?;
    assert_eq!(host.stored::<Seen>("seen"), Some(Seen { starts: 2 }));

    host.store("seen", &Seen { starts: 41 });
    host.start(()).await?;
    assert_eq!(store::get::<Seen>("seen").await?, Some(Seen { starts: 42 }));
    Ok(())
}

#[tinystream::test]
async fn lists_and_deletes_keys() -> Result<()> {
    let _host = TestHost::<Counter>::new();
    store::set_bytes("user/2", vec![2]).await?;
    store::set_bytes("user/1", vec![1]).await?;
    store::set("other", "x").await?;

    assert_eq!(store::keys("user/").await?, ["user/1", "user/2"]);
    store::delete("user/1").await?;
    assert_eq!(store::get_bytes("user/1").await?, None);
    assert_eq!(store::get_bytes("user/2").await?, Some(vec![2]));
    Ok(())
}
