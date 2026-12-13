// SPDX-License-Identifier: MPL-2.0

use cobia_sdk::library::Provider;
use cobia_sdk::metadata::Title;
use cobia_sdk::testing::TestHost;
use cobia_sdk::users::{NewInvite, NewRequest, RequestState};
use cobia_sdk::{Extension, HostError, Result, User, export};

struct Helper;

#[export]
impl Extension for Helper {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Helper)
    }
}

#[cobia_sdk::test]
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
    assert!(invite.url.starts_with("https://cobia.test/invite#"));
    assert_eq!(host.invites()[0].1.scope, Some(serde_json::json!({"libraries": ["Anime"]})));

    let error = ada.invite(NewInvite::new("Too many").uses(5000)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::Refused(_))));
    let error = User::from_id(99).request(NewRequest::new("Anime", &frieren)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::NotFound(_))));
    Ok(())
}

#[cobia_sdk::test]
async fn decides_requests_for_people_who_may() -> Result<()> {
    use cobia_sdk::users::find_request;

    let host = TestHost::<Helper>::new();
    let (ada, bea, cid) = (host.add_user("ada", true), host.add_user("bea", false), host.add_user("cid", false));
    let (first, second) = (host.add_request(), host.add_request());
    assert_eq!(find_request(first).await?.unwrap().state, RequestState::Pending);
    assert_eq!(find_request(99).await?, None);

    let error = bea.approve(first).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::Denied(_))));
    assert_eq!(ada.approve(first).await?.state, RequestState::Approved);
    assert_eq!(host.request_state(first), Some(RequestState::Approved));
    let error = ada.decline(first).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::Refused(_))));

    host.set_permission(cid, "manageRequests", true);
    assert_eq!(cid.decline(second).await?.state, RequestState::Declined);
    assert_eq!(find_request(second).await?.unwrap().state, RequestState::Declined);

    host.set_permission(bea, "invite", false);
    let error = bea.invite(NewInvite::new("For Dee")).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(HostError::Denied(_))));
    Ok(())
}
