// SPDX-License-Identifier: MPL-2.0

use cobia_sdk::accounts::{self, Identity};
use cobia_sdk::testing::TestHost;
use cobia_sdk::{Extension, Result, export};

struct Linker;

#[export]
impl Extension for Linker {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Linker)
    }
}

#[cobia_sdk::test]
async fn links_identities() -> Result<()> {
    let host = TestHost::<Linker>::new();
    let ada = host.add_user("ada", false);
    let bea = host.add_user("bea", false);

    let url = accounts::link_url(Identity::new("42", "ada#0042")).await?;
    assert_eq!(url, "https://cobia.test/link#test-1");
    assert_eq!(accounts::user_of("42").await?, None);

    assert!(host.open_link(&url, ada));
    assert_eq!(accounts::user_of("42").await?, Some(ada));
    assert_eq!(accounts::identity_of(ada).await?, Some(Identity::new("42", "ada#0042")));

    // Each identity links to one account, and each account to one identity.
    host.link(Identity::new("42", "ada#0042"), bea);
    assert_eq!(accounts::identity_of(ada).await?, None);
    accounts::unlink(bea).await?;
    assert!(host.links().is_empty());
    Ok(())
}

#[cobia_sdk::test]
async fn needs_to_know_where_cobia_is() {
    let host = TestHost::<Linker>::new();
    host.set_public_url(None);
    assert!(accounts::link_url(Identity::new("42", "ada")).await.is_err());
    host.set_public_url(Some("https://media.example/"));
    assert!(accounts::link_url(Identity::new("", "nobody")).await.is_err());
    assert_eq!(accounts::link_url(Identity::new("42", "ada")).await.unwrap(), "https://media.example/link#test-1");
}

#[cobia_sdk::test]
async fn links_work_for_ten_minutes() -> Result<()> {
    let host = TestHost::<Linker>::new();
    let ada = host.add_user("ada", false);

    let stale = accounts::link_url(Identity::new("42", "ada")).await?;
    host.advance(std::time::Duration::from_secs(10 * 60)).await;
    assert!(!host.open_link(&stale, ada));
    assert_eq!(accounts::user_of("42").await?, None);

    let fresh = accounts::link_url(Identity::new("42", "ada")).await?;
    assert_ne!(fresh, stale);
    host.advance(std::time::Duration::from_secs(9 * 60)).await;
    assert!(host.open_link(&fresh, ada));
    Ok(())
}
