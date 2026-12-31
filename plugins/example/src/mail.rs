//! `EventSubscriber/MailSubscriber.php`: changes the mails before the program
//! sends them.

use kimai_rs::doctrine::entity::read_text;
use kimai_rs::mail::{Mail, exception};
use php2rs_compatibility_tools::value::Thrown;
use symfony_mime::Email;
use symfony_mime::email::PRIORITY_HIGH;

pub(crate) fn change(mail: Mail<'_>, message: &mut Email) -> Result<(), Thrown> {
    let changed = match mail {
        Mail::Other => {
            let mut subject = b"[Example] ".to_vec();
            subject.extend(message.get_subject().unwrap_or_default());
            message.subject(subject)
        }
        Mail::User(user) => {
            let name = read_text(user, "username")?;
            message.reply_to([format!("help-{name}@example.test")])
        }
        Mail::Registration(_) => message.bcc(["office@example.test"]),
        Mail::PasswordReset(_) => message.priority(PRIORITY_HIGH),
    };
    changed.map(drop).map_err(exception)
}
