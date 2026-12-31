//! `CalDav/CalDavClient.php`: the requests to the calendar.

use std::collections::BTreeMap;
use std::fmt::Display;

use kimai_rs::http_client;
use php2rs_compatibility_tools::value::path::basename;
use php2rs_compatibility_tools::value::strip_tags::strip_tags;
use php2rs_compatibility_tools::value::url::{parse_url, rawurldecode, rawurlencode};
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use quick_xml::escape::partial_escape;
use quick_xml::events::{BytesText, Event};
use quick_xml::{Reader, Writer};
use roxmltree::{Document, Node};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;
use symfony_http_client::native_http_client::NativeHttpClient;

use crate::settings::Settings;

const DAV: &str = "DAV:";
const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
const PROPFIND: &str = include_str!("propfind.xml");
const REPORT: &str = include_str!("report.xml");
const MKCALENDAR: &str = include_str!("mkcalendar.xml");
const XML: &str = "application/xml; charset=utf-8";
const CALENDAR: &str = "text/calendar; charset=utf-8";
/// The letters of an answer that an error shows.
const DETAIL_LENGTH: usize = 300;

/// The client of one calendar. An error is a text.
pub(crate) struct Client<'a> {
    client: NativeHttpClient,
    settings: &'a Settings,
}

/// What a request sends in addition to its method.
struct Message<'a> {
    resource: &'a str,
    body: Option<String>,
    kind: &'a str,
    depth: Option<&'a str>,
}

impl Default for Message<'_> {
    fn default() -> Self {
        Self {
            resource: "",
            body: None,
            kind: XML,
            depth: None,
        }
    }
}

/// An answer with its status.
struct Answer {
    status: i64,
    body: Vec<u8>,
}

fn text(error: impl Display) -> String {
    error.to_string()
}

/// `getMessage()` of an exception of the client.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn message_of(error: Exception) -> String {
    error.message().to_string_lossy().into_owned()
}

/// The text of an XML file without the end of its last line.
fn template(file: &str) -> String {
    file.trim_end().to_owned()
}

impl Answer {
    /// `expect($response, $accepted, $what)`.
    fn expect(self, accepted: &[i64], what: &str) -> Result<Self, String> {
        if accepted.contains(&self.status) {
            return Ok(self);
        }
        let body = String::from_utf8_lossy(&self.body);
        let start: String = body.chars().take(DETAIL_LENGTH).collect();
        let detail = strip_tags(start.as_bytes(), b"");
        let detail = String::from_utf8_lossy(&detail);
        let detail = detail.split_ascii_whitespace().collect::<Vec<_>>();
        let status = self.status;
        Err(if detail.is_empty() {
            format!("{what}: HTTP {status}")
        } else {
            format!("{what}: HTTP {status} ({})", detail.join(" "))
        })
    }
}

/// `string($node)` of XPath.
fn content(node: Node<'_, '_>) -> String {
    let texts = node.descendants().filter(Node::is_text);
    texts.filter_map(|text| text.text()).collect()
}

/// `basename()` of the path in an address, as a text.
fn resource_of(address: &str) -> String {
    let path = parse_url(address.as_bytes()).and_then(|url| url.path);
    let path = path.unwrap_or_else(|| address.as_bytes().to_vec());
    String::from_utf8_lossy(&rawurldecode(basename(&path))).into_owned()
}

/// The body of `MKCALENDAR` with a name and perhaps with a colour.
fn new_calendar(name: &str, color: &str) -> Result<String, quick_xml::Error> {
    let mut reader = Reader::from_str(MKCALENDAR.trim_end());
    let mut writer = Writer::new(Vec::new());
    loop {
        let event = reader.read_event()?;
        let value = match &event {
            Event::Eof => break,
            Event::Empty(tag) if tag.name().as_ref() == "d:displayname" => name,
            Event::Empty(tag) if tag.name().as_ref() == "a:calendar-color" => color,
            _ => {
                writer.write_event(event)?;
                continue;
            }
        };
        if let Event::Empty(tag) = event
            && (value == name || !value.is_empty())
        {
            let end = tag.to_end().into_owned();
            writer.write_event(Event::Start(tag))?;
            let value = BytesText::from_escaped(partial_escape(value));
            writer.write_event(Event::Text(value))?;
            writer.write_event(Event::End(end))?;
        }
    }
    Ok(String::from_utf8_lossy(&writer.into_inner()).into_owned())
}

impl<'a> Client<'a> {
    pub(crate) fn new(settings: &'a Settings) -> Result<Self, String> {
        let client = http_client::create().map_err(message_of)?;
        Ok(Self { client, settings })
    }

    fn request(&self, method: &str, message: Message<'_>) -> Result<Answer, String> {
        let mut headers = PhpArray::new();
        if let Some(depth) = message.depth {
            headers.insert("Depth", depth.into());
        }
        headers.insert("Content-Type", message.kind.into());
        let mut options = php_array!["headers" => headers, "timeout" => self.settings.timeout];
        let Settings {
            username, password, ..
        } = self.settings;
        if !username.is_empty() {
            let account = php_array![username.clone(), password.clone()];
            options.insert("auth_basic", account.into());
        }
        if let Some(body) = message.body {
            options.insert("body", body.into());
        }
        let mut url = self.settings.url.clone().into_bytes();
        url.extend(rawurlencode(message.resource.as_bytes()));
        let response = self
            .client
            .request(method, &url, options)
            .map_err(message_of)?;
        Ok(Answer {
            status: response.get_status_code().map_err(message_of)?,
            body: response
                .get_content(false)
                .map_err(message_of)?
                .as_bytes()
                .to_vec(),
        })
    }

    /// `calendarExists()`.
    pub(crate) fn has_calendar(&self) -> Result<bool, String> {
        let message = Message {
            body: Some(template(PROPFIND)),
            depth: Some("0"),
            ..Message::default()
        };
        let answer = self.request("PROPFIND", message)?;
        if answer.status == 404 {
            return Ok(false);
        }
        answer.expect(&[207], "PROPFIND")?;
        Ok(true)
    }

    /// `createCalendar($name, $color)`: a calendar for events only.
    pub(crate) fn create_calendar(&self) -> Result<(), String> {
        let Settings {
            calendar_name: name,
            calendar_color: color,
            ..
        } = self.settings;
        let message = Message {
            body: Some(new_calendar(name, color).map_err(text)?),
            ..Message::default()
        };
        self.request("MKCALENDAR", message)?
            .expect(&[201], "MKCALENDAR")?;
        Ok(())
    }

    /// `put($resource, $ics)`: makes or replaces an event.
    pub(crate) fn put(&self, resource: &str, event: String) -> Result<(), String> {
        let message = Message {
            resource,
            body: Some(event),
            kind: CALENDAR,
            depth: None,
        };
        self.request("PUT", message)?
            .expect(&[200, 201, 204], &format!("PUT {resource}"))?;
        Ok(())
    }

    /// `delete($resource)`: an event that is not there is no error.
    pub(crate) fn delete(&self, resource: &str) -> Result<(), String> {
        let message = Message {
            resource,
            ..Message::default()
        };
        self.request("DELETE", message)?
            .expect(&[200, 204, 404], &format!("DELETE {resource}"))?;
        Ok(())
    }

    /// `events()`: the data of each event by the name of its resource.
    pub(crate) fn events(&self) -> Result<BTreeMap<String, String>, String> {
        let message = Message {
            body: Some(template(REPORT)),
            depth: Some("1"),
            ..Message::default()
        };
        let answer = self.request("REPORT", message)?;
        let answer = answer.expect(&[207], "REPORT")?;
        let body = String::from_utf8_lossy(&answer.body);
        let document = Document::parse(&body)
            .map_err(|_| "REPORT: the server answered with invalid XML".to_owned())?;
        let nodes = document.descendants();
        let responses = nodes.filter(|node| node.has_tag_name((DAV, "response")));
        let events = responses.filter_map(|response| {
            let mut children = response.children();
            let address = children.find(|node| node.has_tag_name((DAV, "href")))?;
            let mut nodes = response.descendants();
            let data = nodes.find(|node| node.has_tag_name((CALDAV, "calendar-data")))?;
            let (address, data) = (content(address), content(data));
            let address = address.trim();
            let is_event = !address.is_empty() && !data.is_empty();
            is_event.then(|| (resource_of(address), data))
        });
        Ok(events.collect())
    }
}
