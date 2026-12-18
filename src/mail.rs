// SPDX-License-Identifier: AGPL-3.0-or-later

#[cfg(feature = "smtp")]
use lettre::{address::AddressError, message::Mailbox};

use crate::config::Smtp;

pub const NO_PUBLIC_URL: &str = "Cobia doesn't know the address people open it at; set it in Settings → Network";

/// Whether this build can send email and [smtp] has a relay and a valid sender.
#[cfg(feature = "smtp")]
pub fn available(smtp: &Smtp) -> bool {
    smtp.relay_host().is_some() && sender(smtp).is_ok()
}

#[cfg(not(feature = "smtp"))]
pub fn available(_: &Smtp) -> bool {
    false
}

#[cfg(feature = "smtp")]
fn sender(smtp: &Smtp) -> Result<Mailbox, AddressError> {
    smtp.from.as_deref().unwrap_or_default().trim().parse()
}

/// Close enough to tell a typo from an address; the mail server has the final say.
#[cfg(feature = "smtp")]
pub fn plausible(address: &str) -> bool {
    let address = address.trim();

    address.len() <= 254
        && !address.chars().any(|c| c.is_whitespace() || c.is_control())
        && address.parse::<Mailbox>().is_ok_and(|mailbox| {
            let email: &str = mailbox.email.as_ref();
            email == address && mailbox.email.domain().contains('.')
        })
}

#[cfg(not(feature = "smtp"))]
pub fn plausible(_: &str) -> bool {
    false
}

#[cfg(feature = "smtp")]
pub async fn send(smtp: &Smtp, to: &str, subject: &str, body: String) -> anyhow::Result<()> {
    use std::time::Duration;

    use anyhow::Context;
    use lettre::message::header::ContentType;
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

    use crate::config::SmtpSecurity;

    let host = smtp.relay_host().context("email isn't set up; fill in [smtp]")?;
    let from = sender(smtp).context("[smtp] `from` isn't an address")?;
    let to: Mailbox = to.trim().parse().map_err(|_| anyhow::anyhow!("{:?} isn't an email address", to.trim()))?;

    let message = Message::builder().from(from).to(to).subject(subject).header(ContentType::TEXT_PLAIN).body(body)?;

    let mut transport = match smtp.security {
        SmtpSecurity::Starttls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?,
        SmtpSecurity::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(host)?,
        SmtpSecurity::None => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
    }
    .port(smtp.relay_port())
    .timeout(Some(Duration::from_secs(20)));

    if let Some(username) = smtp.username.as_deref().filter(|u| !u.is_empty()) {
        transport = transport.credentials(Credentials::new(username.into(), smtp.password.clone().unwrap_or_default()));
    }

    transport.build().send(message).await.with_context(|| format!("can't send email through {host}"))?;
    Ok(())
}

#[cfg(not(feature = "smtp"))]
pub async fn send(_: &Smtp, _: &str, _: &str, _: String) -> anyhow::Result<()> {
    anyhow::bail!("this Cobia was built without email; rebuild it with the `smtp` feature")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_requires_smtp_support_and_a_valid_sender() {
        let smtp = Smtp { host: Some("smtp.example.com".into()), ..Smtp::default() };
        assert!(!available(&smtp));
        assert!(!available(&Smtp { from: Some("user@.com".into()), ..smtp.clone() }));

        let smtp = Smtp { from: Some(" Cobia <cobia@example.com> ".into()), ..smtp };
        assert_eq!(available(&smtp), cfg!(feature = "smtp"));
        assert!(!available(&Smtp { host: Some(" ".into()), ..smtp }));
    }

    #[cfg(feature = "smtp")]
    #[test]
    fn account_email_must_be_a_bare_mailbox_address() {
        assert!(plausible(" user+tag@example.com "));
        for invalid in ["user@.", "user@.com", "user@a@b.com", "user@example..com", "Name <user@example.com>"] {
            assert!(!plausible(invalid), "{invalid}");
        }
    }
}
