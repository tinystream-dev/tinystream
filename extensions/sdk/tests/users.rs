// SPDX-License-Identifier: MPL-2.0

use tinystream::library::Provider;
use tinystream::metadata::Title;
use tinystream::testing::TestHost;
use tinystream::users::{NewInvite, NewRequest, RequestState};
use tinystream::{Extension, HostError, Result, User, export};

struct Helper;

#[export]
impl Extension for Helper {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Helper)
    }
}

#[tinystream::test]
async fn acts_on_peoples_behalf() -> Result<()> {
    let host = TestHost::<Helper>::new();
    let frieren = Title {
        provider: Provider::Anilist,
        id: "154587".into(),
        name: "Frieren".into(),
        year: Some(2023),
        overview: None,
        poster: None,
    };
    let ada = host.add_user("ada", false);

    let account = ada.account().await?.unwrap();
    assert_eq!((account.username.as_str(), account.admin), ("ada", false));
    assert_eq!(User::from_id(99).account().await?, None);

    let made = ada.request(NewRequest::new("Anime", &frieren).note("please")).await?;
    assert_eq!(made.state, RequestState::Pending);
    let (who, request) = &host.title_requests()[0];
    assert_eq!((*who, request.title_id.as_str(), request.note.as_deref()), (ada, "154587", Some("please")));

    let invite = ada.invite(NewInvite::new("For Bea").uses(2).libraries(["Anime"])).await?;
    assert!(invite.url.starts_with("https://tinystream.test/invite#"));
    assert_eq!(host.invites()[0].1.scope, Some(serde_json::json!({"libraries": ["Anime"]})));

    let error = ada.invite(NewInvite::new("Too many").uses(5000)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::Refused(_))));
    let error = User::from_id(99).request(NewRequest::new("Anime", &frieren)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::NotFound(_))));
    Ok(())
}
