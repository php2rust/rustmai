//! `Report/VisitFilter.php`: if a request for a link is the client who reads
//! the report. The programs that show a preview of a link in a chat are not,
//! and neither is somebody who is signed in.

/// Parts of the names of programs. The name of Microsoft Teams is not here,
/// because its browser is used by persons.
const PREVIEW_BOTS: [&str; 18] = [
    "slackbot",
    "slack-imgproxy",
    "facebookexternalhit",
    "facebot",
    "twitterbot",
    "linkedinbot",
    "whatsapp",
    "telegrambot",
    "discordbot",
    "skypeuripreview",
    "microsoftpreview",
    "google-pagerenderer",
    "embedly",
    "iframely",
    "bot",
    "crawler",
    "spider",
    "preview",
];

/// `isPreviewBot($userAgent)`.
fn is_preview_bot(user_agent: &str) -> bool {
    let user_agent = user_agent.trim().to_ascii_lowercase();
    user_agent.is_empty() || PREVIEW_BOTS.iter().any(|name| user_agent.contains(name))
}

/// `countsAsClientVisit($userAgent, $loggedIn)`.
pub(crate) fn counts(user_agent: &str, is_signed_in: bool) -> bool {
    !is_signed_in && !is_preview_bot(user_agent)
}
