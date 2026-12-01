// SPDX-License-Identifier: MPL-2.0

//! A section in people's settings: each person picks the name bots call them, kept in the
//! extension's store.

use tinystream::prelude::*;

#[derive(Debug, PartialEq, Action)]
enum Act {
    Save,
    Clear,
}

struct Nicknames;

fn key(user: User) -> String {
    format!("nickname/{}", user.id())
}

#[export]
impl Extension for Nicknames {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Nicknames)
    }
}

#[export]
impl UserSettings for Nicknames {
    type Action = Act;

    async fn view(&self, user: User) -> Result<View<Act>> {
        let nickname: Option<String> = store::get(&key(user)).await?;
        let input = Field::text("nickname", "Nickname").help("What bots call you, instead of your username.");

        let mut section = view::section("Nickname").child(view::input(input).value(&nickname));
        section = match nickname {
            Some(_) => {
                section.child(view::button("Save", Act::Save).primary()).child(view::button("Clear", Act::Clear))
            },
            None => section.child(view::button("Save", Act::Save).primary()),
        };
        Ok(section.into())
    }

    async fn act(&self, user: User, action: Act, values: Values) -> Result<Reply<Act>> {
        match action {
            Act::Save => match values.get::<Option<String>>("nickname")? {
                Some(nickname) if nickname.trim().chars().count() > 32 => {
                    Ok(Reply::toast("Nicknames are up to 32 characters"))
                },
                Some(nickname) => {
                    store::set(&key(user), nickname.trim()).await?;
                    Ok(Reply::toast("Saved"))
                },
                None => Ok(Reply::toast("Type a nickname first")),
            },
            Act::Clear => {
                store::delete(&key(user)).await?;
                Ok(Reply::refresh())
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use tinystream::testing::TestHost;

    use super::*;

    #[tinystream::test]
    async fn saves_and_clears_a_nickname() -> Result<()> {
        let host = TestHost::<Nicknames>::new();
        host.start(()).await?;
        let ada = host.add_user("ada", false);
        assert!(host.view(ada).await?.button("Clear").is_none());

        let reply = host.act(ada, Act::Save, Values::new().with("nickname", " Countess ")).await?;
        assert_eq!(reply, Reply::toast("Saved"));
        assert_eq!(host.stored::<String>("nickname/1").as_deref(), Some("Countess"));
        assert!(host.view(ada).await?.button("Clear").is_some());

        assert_eq!(host.act(ada, Act::Clear, Values::new()).await?, Reply::refresh());
        assert_eq!(host.stored::<String>("nickname/1"), None);
        Ok(())
    }

    #[tinystream::test]
    async fn needs_a_nickname_to_save() -> Result<()> {
        let host = TestHost::<Nicknames>::new();
        host.start(()).await?;
        let reply = host.act(host.add_user("ada", false), Act::Save, Values::new().with("nickname", "")).await?;
        assert_eq!(reply, Reply::toast("Type a nickname first"));
        Ok(())
    }
}
