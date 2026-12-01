// SPDX-License-Identifier: MPL-2.0

use tinystream::accounts::{self, Identity};
use tinystream::form::Field;
use tinystream::testing::TestHost;
use tinystream::view::{self, Node, Reply, View};
use tinystream::{Action, Extension, Result, User, UserSettings, Values, export, store};

#[derive(Debug, Clone, PartialEq, Action)]
enum Act {
    Unlink,
    Save,
    Forget(String),
    Rename { id: i64, name: String },
}

struct Bot;

#[export]
impl Extension for Bot {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Bot)
    }
}

#[export]
impl UserSettings for Bot {
    type Action = Act;

    async fn view(&self, user: User) -> Result<View<Act>> {
        let loud: bool = store::get(&format!("loud/{}", user.id())).await?.unwrap_or(false);
        let section = match accounts::identity_of(user).await? {
            Some(identity) => view::section("Discord").child(
                view::row("Linked as").detail(identity.name).child(view::button("Unlink", Act::Unlink).danger()),
            ),
            None => view::section("Discord").child(view::info("Not linked yet.")),
        };
        Ok(section
            .child(view::input(Field::toggle("loud", "Loud")).value(loud))
            .child(view::button("Save", Act::Save).primary())
            .into())
    }

    async fn act(&self, user: User, action: Act, values: Values) -> Result<Reply<Act>> {
        match action {
            Act::Unlink => {
                accounts::unlink(user).await?;
                view::changed(user);
                Ok(Reply::refresh())
            },
            Act::Save => {
                store::set(&format!("loud/{}", user.id()), &values.get::<bool>("loud")?).await?;
                Ok(Reply::toast("Saved"))
            },
            Act::Forget(what) => Ok(Reply::navigate(format!("/forget/{what}"))),
            Act::Rename { id, name } => Ok(Reply::replace(view::section::<Act>(format!("{id} is {name}")))),
        }
    }
}

#[tinystream::test]
async fn shows_a_section_and_handles_its_buttons() -> Result<()> {
    let host = TestHost::<Bot>::new();
    host.start(()).await?;
    let ada = host.add_user("ada", false);
    host.link(Identity::new("42", "ada#0042"), ada);

    let shown = host.view(ada).await?;
    assert_eq!(shown.texts(), ["Discord", "Linked as", "ada#0042", "Unlink", "Loud", "Save"]);
    let parents: Vec<Option<u32>> = shown.flatten().iter().map(|(parent, _)| *parent).collect();
    assert_eq!(parents, [None, Some(0), Some(1), Some(0), Some(0)]);

    let unlink = shown.button("Unlink").unwrap().clone();
    assert_eq!(host.act(ada, unlink, Values::new()).await?, Reply::Refresh);
    assert_eq!(host.views_changed(), [Some(ada)]);
    assert!(host.view(ada).await?.shows("Not linked yet."));

    let reply = host.act(ada, Act::Save, Values::new().with("loud", true)).await?;
    assert_eq!(reply, Reply::Toast("Saved".into()));
    let input = host.view(ada).await?.flatten().into_iter().find_map(|(_, node)| match node {
        Node::Input(input) => input.value.clone(),
        _ => None,
    });
    assert_eq!(input, Some(serde_json::json!(true)));
    Ok(())
}

#[test]
fn writes_actions_with_their_values() {
    let cases = [
        (Act::Unlink, "unlink"),
        (Act::Forget("ab:c".into()), "forget:[\"ab:c\"]"),
        (Act::Rename { id: 4, name: "x".into() }, "rename:[4,\"x\"]"),
    ];
    for (action, written) in cases {
        assert_eq!(action.encode(), written);
        assert_eq!(Act::decode(written), Some(action));
    }
    assert_eq!(Act::decode("explode"), None);
    assert_eq!(Act::decode("forget:[1]"), None);
    assert_eq!(Act::decode("unlink:[]"), None);
}

#[test]
fn reads_inputs_like_settings() {
    let values = Values::new().with("loud", "yes").with("name", "ada");
    assert_eq!(values.get::<bool>("loud").unwrap_err().to_string(), "loud should be on or off");
    assert_eq!(values.get::<String>("name").unwrap(), "ada");
    assert_eq!(values.get::<String>("topic").unwrap_err().to_string(), "topic is needed");
    assert_eq!(values.get::<Option<String>>("topic").unwrap(), None);
    assert!(!Values::new().get::<bool>("loud").unwrap());
}
