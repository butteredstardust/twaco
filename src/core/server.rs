//! Blocking ThingWorx HTTP transport.
//!
//! The transport covers entity export/import, the live Rhino parse used by deploy, and generic
//! service calls, plus the two guarded entity-delete transports. There is deliberately no PUT
//! to reach for. HTTPS uses the operating
//! system trust store through ureq's platform verifier, and redirects are refused so basic-auth
//! credentials are never carried to a host the server names.

use super::codes::{Coded, ErrorCode};
use super::entity::key::{EntityKey, ServiceTarget};
use super::profile::{Profile, Secret};
use super::scan;
use serde::Deserialize;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const XSRF_VALUE: &str = "TWX-XSRF-TOKEN-VALUE";

/// How long a connection may take to open. A request's own timeout still bounds the whole call.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The pause before a failed GET is tried once more. A read changes nothing on the server, so a
/// connection that dropped (a restarting proxy, a reset under load) costs one retry, not a
/// failed status or deploy; a POST or DELETE is never repeated, since it may have arrived.
const GET_RETRY_PAUSE: Duration = Duration::from_millis(250);

/// Largest response body read from a 2xx answer, in bytes. An export or a repository download
/// can be large, so this is a safety net against runaway memory use, not a quota.
const MAX_BODY_BYTES: u64 = 1024 * 1024 * 1024;

/// Largest response body read from a non-2xx answer, in bytes. Only a short message is used
/// from an error body, so a small cap bounds memory when a server or proxy sends a page.
const MAX_ERROR_BODY_BYTES: u64 = 1024 * 1024;

/// How many body bytes `send` reads for a success status and for any other status.
#[derive(Clone, Copy)]
struct BodyLimits {
    success: u64,
    error: u64,
}

impl BodyLimits {
    const DEFAULT: Self = Self {
        success: MAX_BODY_BYTES,
        error: MAX_ERROR_BODY_BYTES,
    };

    fn for_status(self, status: u16) -> u64 {
        if (200..300).contains(&status) {
            self.success
        } else {
            self.error
        }
    }
}

/// The Importer's observed flags. Without
/// `overwriteConfigurationTableValues` an edited configuration table imports and silently keeps
/// its old rows.
const IMPORT_QUERY: &str =
    "purpose=import&usedefaultdataprovider=false&usedefaultqueueprovider=false\
&WithSubsystems=false&IgnoreBadValueStreamData=false&overwriteConfigurationTableValues=true\
&overwritePropertyValues=true";

#[derive(Clone, Debug)]
pub struct Client {
    profile: Profile,
    /// Built once, so every request reuses its connection pool. A deploy makes hundreds of
    /// requests, and a new agent per request meant a new connection each time.
    agent: ureq::Agent,
    /// What an error message must never repeat: see [`secrets_of`].
    secrets: Vec<Secret>,
    /// The account imports run as, asked once: see [`Client::import_account`].
    import_account: std::sync::OnceLock<Option<String>>,
}

/// TLS that trusts what the operating system trusts, so HTTPS works behind a proxy that
/// re-signs traffic with a root installed in the system store (corporate TLS inspection).
/// Every agent twaco builds uses it; ureq's default trusts only its bundled roots.
pub(crate) fn platform_tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

impl Client {
    pub fn new(profile: Profile) -> Self {
        let tls_config = platform_tls();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            // A server that is down should say so in seconds, not after the whole budget.
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .tls_config(tls_config)
            .user_agent(concat!("twaco/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let secrets = secrets_of(&profile);
        Self {
            profile,
            agent,
            secrets,
            import_account: std::sync::OnceLock::new(),
        }
    }

    /// The account an import runs as, which tells its ApplicationLog lines from another user's:
    /// the profile's username, or for a key-only profile the key's user as the server names it,
    /// asked once and only when an import failed. `None` when the server will not say; then no
    /// log line is attributed to the import, since any user's could be taken for its reason.
    fn import_account(&self) -> Option<&str> {
        if !self.profile.signs_in_with_app_key() {
            return Some(&self.profile.username);
        }
        self.import_account
            .get_or_init(|| {
                let reply = self
                    .call_service(
                        &ServiceTarget::platform("Resources", "CurrentSessionInfo"),
                        "GetCurrentUser",
                        &serde_json::json!({}),
                        Duration::from_secs(10),
                    )
                    .ok()??;
                let user = info_table_rows(Some(&reply), "GetCurrentUser")
                    .ok()?
                    .first()?
                    .get("result")?
                    .as_str()?;
                Some(user.to_string()).filter(|user| !user.trim().is_empty())
            })
            .as_deref()
    }

    /// Fetch `GET <base>/<Collection>/<Name>` as raw, validated UTF-8 XML bytes.
    pub(crate) fn fetch_entity(&self, key: &EntityKey) -> Result<Vec<u8>, ServerError> {
        // MediaEntities' ordinary REST resource is the media bytes, even with `Accept: text/xml`.
        // ThingWorx's read-only Exporter route returns the entity XML when the entity
        // representation (rather than its REST view) is required.
        let exporter = if key.collection() == "MediaEntities" {
            "Exporter/"
        } else {
            ""
        };
        let url = format!("{}/{exporter}{}", self.base(), key.url_path());
        let response = self.request(Method::Get, &url, Shape::JSON.accepting("text/xml"), None)?;
        let body = checked(&self.secrets, Method::Get, url.clone(), response)?;
        // The Exporter answers a missing entity with an empty collection and HTTP 200, where the
        // ordinary route says 404; report it the same way so callers see it as absent.
        if !exporter.is_empty() && !holds_media_entity(&body) {
            return Err(ServerError::Http {
                method: Method::Get,
                status: 404,
                url: scrub(&self.secrets, &url),
                body: format!("Entity Not Found : [{}]", key.name()),
            });
        }
        Ok(body)
    }

    /// Fetch the ordinary REST representation of an entity as JSON. This is distinct from
    /// `fetch_entity`, whose export XML deliberately excludes live configuration values.
    pub(crate) fn fetch_entity_json(
        &self,
        key: &EntityKey,
    ) -> Result<serde_json::Value, ServerError> {
        let url = format!("{}/{}", self.base(), key.url_path());
        let response = self.request(Method::Get, &url, Shape::JSON, None)?;
        let bytes = checked(&self.secrets, Method::Get, url.clone(), response)?;
        serde_json::from_slice(&bytes)
            .map_err(|error| self.invalid_response(Method::Get, &url, error.to_string()))
    }

    /// The entities of a collection, from its REST listing.
    pub(crate) fn list_entity_rows(
        &self,
        collection: &str,
    ) -> Result<Vec<serde_json::Value>, ServerError> {
        let url = format!("{}/{}", self.base(), encode_path_segment(collection));
        let response = self.request(Method::Get, &url, Shape::JSON, None)?;
        let bytes = checked(&self.secrets, Method::Get, url.clone(), response)?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|error| self.invalid_response(Method::Get, &url, error.to_string()))?;
        let rows = info_table_rows(Some(&value), "the listing")
            .map_err(|why| self.invalid_response(Method::Get, &url, why))?;
        Ok(rows.clone())
    }

    /// The names of every entity of a collection, from its REST listing.
    pub(crate) fn list_entity_names(&self, collection: &str) -> Result<Vec<String>, ServerError> {
        Ok(self
            .list_entity_rows(collection)?
            .iter()
            .filter_map(|row| row.get("name").and_then(serde_json::Value::as_str))
            .map(str::to_string)
            .collect())
    }

    /// Whether the server has an entity: its REST address answers 404 when it does not. The
    /// Exporter cannot say (it answers 200 with an empty export), and for MediaEntities
    /// `fetch_entity` goes through the Exporter, so this asks the plain address for JSON.
    pub(crate) fn entity_exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
        let url = format!("{}/{}", self.base(), key.url_path());
        let response = self.request(Method::Get, &url, Shape::JSON, None)?;
        match checked_bytes(&self.secrets, Method::Get, url, response) {
            Ok(_) => Ok(true),
            Err(error) if error.is_not_found() => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Delete through Composer's REST route. The repeated content-negotiation query parameters
    /// and XMLHttpRequest header are required: without them DataShapes and Mashups answer 500.
    pub(crate) fn delete_entity_rest(&self, key: &EntityKey) -> Result<(), ServerError> {
        let url = format!(
            "{}/{}?Accept=application%2Fjson&Content-Type=application%2Fjson",
            self.base(),
            key.url_path()
        );
        let response = self.request(Method::Delete, &url, Shape::JSON, None)?;
        checked(&self.secrets, Method::Delete, url, response).map(|_| ())
    }

    /// A file of a FileRepository, exactly as stored: the `FileRepositories` servlet that
    /// Composer's download links point at. `path` is slash-separated from the repository root.
    pub(crate) fn download_file(
        &self,
        repository: &str,
        path: &str,
    ) -> Result<Vec<u8>, ServerError> {
        let segments: Vec<String> = path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(encode_path_segment)
            .collect();
        let url = format!(
            "{}/FileRepositories/{}/{}",
            self.base(),
            encode_path_segment(repository),
            segments.join("/")
        );
        let response = self.request(Method::Get, &url, Shape::JSON.without_accept(), None)?;
        checked_bytes(&self.secrets, Method::Get, url, response)
    }

    /// A file the web application serves, such as `Builder/index.html`, exactly as served.
    /// Read-only.
    pub(crate) fn fetch_web_file(&self, path: &str) -> Result<Vec<u8>, ServerError> {
        let url = format!("{}/{path}", self.base());
        let response = self.request(Method::Get, &url, Shape::JSON.without_accept(), None)?;
        checked_bytes(&self.secrets, Method::Get, url, response)
    }

    /// Import one entity document through the Importer, sending its bytes exactly as given.
    ///
    /// The observed failure for an import that cannot succeed is an HTTP error (406), but a 2xx
    /// is not taken on trust either: anything other than the body `success` is a failure.
    /// Neither says the server *kept* what was sent, since a configuration table
    /// its template does not define is dropped while the import still says `success`. Only
    /// reading the entity back can show that, which is the caller's job.
    pub(crate) fn import_entity(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError> {
        self.import_with(file_name, xml, IMPORT_QUERY)
    }

    /// An export file (XML, or a zip of them) through the Importer, as Composer's Import from
    /// File does. Composer's default is to keep the server's property values and configuration
    /// table rows; the flags say otherwise.
    pub(crate) fn import_file(
        &self,
        file_name: &str,
        bytes: &[u8],
        overwrite_property_values: bool,
        overwrite_configuration_tables: bool,
    ) -> Result<(), ServerError> {
        let query = format!(
            "purpose=import&usedefaultdataprovider=false&usedefaultqueueprovider=false&WithSubsystems=false\
             &IgnoreBadValueStreamData=false&overwritePropertyValues={overwrite_property_values}\
             &overwriteConfigurationTableValues={overwrite_configuration_tables}"
        );
        self.import_with(file_name, bytes, &query)
    }

    fn import_with(&self, file_name: &str, xml: &[u8], query: &str) -> Result<(), ServerError> {
        let url = format!("{}/Importer?{query}", self.base());
        let boundary = boundary_for(xml);
        let body = multipart(&boundary, file_name, xml);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let started = crate::core::logs::now_ms();
        let response = self.request(
            Method::Post,
            &url,
            Shape::JSON.sending(&content_type),
            Some(&body),
        )?;
        let reply = match checked(&self.secrets, Method::Post, url.clone(), response) {
            // The Importer's 406 says only that the import failed; ApplicationLog says why.
            Err(ServerError::Http {
                method,
                status: 406,
                url,
                body,
            }) => {
                let now = || crate::core::logs::now_ms();
                let ended = now();
                let reason = self.import_account().and_then(|user| {
                    crate::core::logs::import_failure(
                        self,
                        user,
                        started,
                        ended,
                        crate::core::logs::Wait::default(),
                        &now,
                        &std::thread::sleep,
                    )
                });
                let body = match reason {
                    Some(reason) => {
                        let reason = scrub(&self.secrets, &reason);
                        if body.is_empty() {
                            format!("the server logged: {reason}")
                        } else {
                            format!("{body}; the server logged: {reason}")
                        }
                    }
                    None => body,
                };
                return Err(ServerError::Http {
                    method,
                    status: 406,
                    url,
                    body,
                });
            }
            other => other?,
        };
        let reply = String::from_utf8(reply).expect("checked validated UTF-8");
        if reply.trim().eq_ignore_ascii_case("success") {
            Ok(())
        } else {
            Err(ServerError::Rejected {
                method: Method::Post,
                url: scrub(&self.secrets, &url),
                body: excerpt(&scrub(&self.secrets, &reply)),
            })
        }
    }

    /// The `Exporter`'s XML for a route: `Things/X` (one entity), `Things` (a collection), or
    /// empty (everything), with `project` narrowing either of the last two to one project.
    pub(crate) fn export_xml(
        &self,
        collection: Option<&str>,
        name: Option<&str>,
        project: Option<&str>,
    ) -> Result<Vec<u8>, ServerError> {
        let mut url = format!("{}/Exporter", self.base());
        if let Some(collection) = collection {
            url.push('/');
            url.push_str(&encode_path_segment(collection));
            if let Some(name) = name {
                url.push('/');
                url.push_str(&encode_path_segment(name));
            }
        }
        if let Some(project) = project {
            url.push_str("?projectName=");
            url.push_str(&encode_path_segment(project));
        }
        let response = self.request(
            Method::Get,
            &url,
            Shape::JSON
                .accepting("text/xml")
                .within(Duration::from_secs(600)),
            None,
        )?;
        checked(&self.secrets, Method::Get, url, response)
    }

    /// Send an extension package to `ExtensionPackageUploader`, as Composer's import dialog does.
    /// With `validate` the server checks the package and installs nothing; without, it installs.
    /// The answer is the server's JSON report. A package it cannot read is a bare 406.
    pub(crate) fn upload_extension(
        &self,
        file_name: &str,
        zip: &[u8],
        validate: bool,
    ) -> Result<serde_json::Value, ServerError> {
        let url = format!(
            "{}/ExtensionPackageUploader?purpose=import&validate={validate}",
            self.base()
        );
        let boundary = boundary_for(zip);
        let body = multipart(&boundary, file_name, zip);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let response = self.request(
            Method::Post,
            &url,
            Shape::JSON
                .accepting("*/*")
                .sending(&content_type)
                .within(Duration::from_secs(600)),
            Some(&body),
        )?;
        // A refused or queued install answers 406 with the same report as a success, which
        // says why.
        if response.status == 406 {
            // Scrubbed as an error body is: the report's messages are printed.
            let text = scrub(&self.secrets, &String::from_utf8_lossy(&response.body));
            if let Ok(mut report) = serde_json::from_str::<serde_json::Value>(&text) {
                if report.get("rows").is_some() {
                    scrub_strings(&self.secrets, &mut report);
                    return Ok(report);
                }
            }
        }
        let reply = checked(&self.secrets, Method::Post, url.clone(), response)?;
        let text = scrub(&self.secrets, &String::from_utf8_lossy(&reply));
        let mut report: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| self.invalid_response(Method::Post, &url, error.to_string()))?;
        scrub_strings(&self.secrets, &mut report);
        Ok(report)
    }

    /// Ask ThingWorx's Rhino parser to validate one service body.
    ///
    /// This is intentionally not a generic service-call escape hatch. Deploy is required to
    /// fail closed on this exact gate, and its four response fields are part of the contract.
    pub(crate) fn check_script(&self, script: &str) -> Result<ScriptCheck, ServerError> {
        const ROUTE: &str = "Resources/ScriptServices/Services/CheckScriptWithLinesAndColumns";
        let url = format!("{}/{ROUTE}", self.base());
        let body = serde_json::to_vec(&serde_json::json!({ "script": script }))
            .expect("a string always serialises as JSON");
        let response = self.request(Method::Post, &url, Shape::JSON, Some(&body))?;
        let reply = checked(&self.secrets, Method::Post, url.clone(), response)?;
        let parsed: ScriptCheckResponse = serde_json::from_slice(&reply)
            .map_err(|error| self.invalid_response(Method::Post, &url, error.to_string()))?;
        if parsed.rows.len() != 1 {
            return Err(self.invalid_response(
                Method::Post,
                &url,
                format!("expected one row, got {}", parsed.rows.len()),
            ));
        }
        // The compiler message can echo script text, so it passes the shared redaction.
        let mut row = parsed.rows.into_iter().next().expect("length checked");
        row.message = scrub(&self.secrets, &row.message);
        Ok(row)
    }

    /// Execute one opaque ThingWorx service call.
    ///
    /// This call has no dry run: the command line names exactly what to execute, and the client
    /// cannot know whether an arbitrary service writes. The MCP surface must make its
    /// own, separate decision about how to expose service execution.
    pub(crate) fn call_service(
        &self,
        target: &ServiceTarget,
        service: &str,
        parameters: &serde_json::Value,
        timeout: Duration,
    ) -> Result<Option<serde_json::Value>, ServerError> {
        let url = format!(
            "{}/{}/Services/{}",
            self.base(),
            target.url_path(),
            encode_path_segment(service)
        );
        // The parameters can carry a credential (`db`'s EncryptPropertyValue), so the body is
        // sized up front, as a serialised copy that grows would leave earlier buffers behind,
        // and zeroed on drop.
        let mut sizer = ByteCount(0);
        serde_json::to_writer(&mut sizer, parameters).expect("JSON values always serialise");
        let mut body = zeroize::Zeroizing::new(Vec::with_capacity(sizer.0));
        serde_json::to_writer(&mut *body, parameters).expect("JSON values always serialise");
        let response = self.request(
            Method::Post,
            &url,
            Shape::JSON.within(timeout),
            Some(body.as_slice()),
        );
        // The transport has sent it and read the reply; clear it before the reply is parsed.
        drop(body);
        let reply = checked(&self.secrets, Method::Post, url.clone(), response?)?;
        if reply.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        serde_json::from_slice(&reply)
            .map(Some)
            .map_err(|error| self.invalid_response(Method::Post, &url, error.to_string()))
    }

    /// Send one request with the standard Composer headers and read the whole answer.
    ///
    /// WARNING: Every server call goes through here, so the sign-in and XSRF headers are never
    /// missing. A call changes only what `shape` names; the headers are never passed in whole.
    fn request(
        &self,
        method: Method,
        url: &str,
        shape: Shape<'_>,
        body: Option<&[u8]>,
    ) -> Result<Response, ServerError> {
        let (sign_in, credential) = self.sign_in();
        let mut headers = vec![
            (sign_in, credential.expose()),
            ("Content-Type", shape.content_type),
            ("X-XSRF-TOKEN", XSRF_VALUE),
            ("X-Requested-With", "XMLHttpRequest"),
        ];
        if let Some(accept) = shape.accept {
            headers.push(("Accept", accept));
        }
        transport_with_timeout(
            &self.secrets,
            &self.agent,
            method,
            url,
            &headers,
            body,
            shape.timeout,
        )
    }

    /// An `InvalidResponse` with every secret removed from the address and the reason.
    fn invalid_response(&self, method: Method, url: &str, why: impl fmt::Display) -> ServerError {
        ServerError::InvalidResponse {
            method,
            url: scrub(&self.secrets, url),
            why: scrub(&self.secrets, &why.to_string()),
        }
    }

    fn base(&self) -> &str {
        self.profile.url.trim_end_matches('/')
    }

    /// The header that signs a request in, and its value in a buffer that is zeroed when the
    /// request is done: the profile's `appKey`, or Basic `Authorization` with its username and
    /// password. The HTTP client copies the value into its own header map, which twaco cannot
    /// reach.
    fn sign_in(&self) -> (&'static str, Secret) {
        match &self.profile.app_key {
            Some(key) if self.profile.signs_in_with_app_key() => ("appKey", key.clone()),
            _ => ("Authorization", self.basic_authorization()),
        }
    }

    fn basic_authorization(&self) -> Secret {
        let token = base64_secret(user_password(&self.profile).expose().as_bytes());
        let mut header = Secret::with_capacity("Basic ".len() + token.expose().len());
        header.push_str("Basic ");
        header.push_str(token.expose());
        header
    }
}

/// The `rows` of an InfoTable reply. A reply with no `rows` array, or no reply at all, is an
/// error: reading it as an empty table turns a malformed answer into a quiet "nothing found".
///
/// The error text names `what` was asked, for the caller's own error type to carry.
pub(crate) fn info_table_rows<'a>(
    reply: Option<&'a serde_json::Value>,
    what: &str,
) -> Result<&'a Vec<serde_json::Value>, String> {
    reply
        .and_then(|value| value.get("rows"))
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{what} returned no rows"))
}

/// What a request may change in the standard header set: Composer sends JSON content negotiation
/// and `X-Requested-With` on every call, even a GET, and some routes answer differently without
/// them.
#[derive(Clone, Copy)]
struct Shape<'a> {
    accept: Option<&'a str>,
    content_type: &'a str,
    timeout: Option<Duration>,
}

impl<'a> Shape<'a> {
    const JSON: Self = Self {
        accept: Some("application/json"),
        content_type: "application/json",
        timeout: None,
    };

    /// Ask for another representation, such as the Exporter's XML.
    fn accepting(self, accept: &'a str) -> Self {
        Self {
            accept: Some(accept),
            ..self
        }
    }

    /// Send no `Accept`. A file download has no media type to negotiate, and a narrow `Accept`
    /// makes the server refuse a binary file with 406.
    fn without_accept(self) -> Self {
        Self {
            accept: None,
            ..self
        }
    }

    /// Declare the body's own media type, such as a multipart upload.
    fn sending(self, content_type: &'a str) -> Self {
        Self {
            content_type,
            ..self
        }
    }

    /// Bound this call by `timeout` instead of the client's default.
    fn within(self, timeout: Duration) -> Self {
        Self {
            timeout: Some(timeout),
            ..self
        }
    }
}

/// The one row returned by `CheckScriptWithLinesAndColumns`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScriptCheck {
    pub(crate) status: bool,
    pub(crate) line_number: usize,
    pub(crate) column_number: usize,
    pub(crate) message: String,
}

#[derive(Deserialize)]
struct ScriptCheckResponse {
    rows: Vec<ScriptCheck>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Delete => "DELETE",
        })
    }
}

/// Debug says what Display says: the fields hold addresses as written, credentials and all, and
/// a panic or a `{:?}` must not print them.
impl fmt::Debug for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ServerError({self})")
    }
}

pub enum ServerError {
    InvalidUrl(String),
    Transport {
        method: Method,
        url: String,
        why: String,
    },
    Http {
        method: Method,
        status: u16,
        url: String,
        body: String,
    },
    /// A 2xx whose body is not the success the endpoint promises.
    Rejected {
        method: Method,
        url: String,
        body: String,
    },
    UnsupportedCharset(String),
    InvalidUtf8 {
        at: usize,
    },
    InvalidResponse {
        method: Method,
        url: String,
        why: String,
    },
    /// The response body is larger than the size limit, so reading stopped.
    ResponseTooLarge {
        method: Method,
        url: String,
        limit: u64,
    },
}

impl ServerError {
    /// The same error with every secret removed from its text fields. An entity name or a
    /// service parameter can hold a secret, and the request URL then carries it.
    fn scrubbed(self, secrets: &[Secret]) -> Self {
        let clean = |text: String| scrub(secrets, &text);
        match self {
            ServerError::InvalidUrl(why) => ServerError::InvalidUrl(clean(why)),
            ServerError::Transport { method, url, why } => ServerError::Transport {
                method,
                url: clean(url),
                why: clean(why),
            },
            ServerError::Http {
                method,
                status,
                url,
                body,
            } => ServerError::Http {
                method,
                status,
                url: clean(url),
                body: clean(body),
            },
            ServerError::Rejected { method, url, body } => ServerError::Rejected {
                method,
                url: clean(url),
                body: clean(body),
            },
            ServerError::InvalidResponse { method, url, why } => ServerError::InvalidResponse {
                method,
                url: clean(url),
                why: clean(why),
            },
            ServerError::ResponseTooLarge { method, url, limit } => ServerError::ResponseTooLarge {
                method,
                url: clean(url),
                limit,
            },
            // The charset text comes from the server's Content-Type header.
            ServerError::UnsupportedCharset(charset) => {
                ServerError::UnsupportedCharset(clean(charset))
            }
            ServerError::InvalidUtf8 { at } => ServerError::InvalidUtf8 { at },
        }
    }

    pub(crate) fn is_not_found(&self) -> bool {
        matches!(self, ServerError::Http { status: 404, .. })
    }
}

impl fmt::Display for ServerError {
    /// Every message passes through here on its way out, so credentials written into the
    /// profile's address are hidden wherever the address appears, a transport error's own text
    /// included.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = String::new();
        self.describe(&mut text)?;
        f.write_str(&super::profile::hide_url_credentials(&text))
    }
}

impl ServerError {
    fn describe(&self, f: &mut String) -> fmt::Result {
        use std::fmt::Write;
        match self {
            ServerError::InvalidUrl(why) => write!(f, "invalid server URL: {why}"),
            ServerError::Transport { method, url, why } => {
                write!(f, "{method} {url} could not be reached: {why}")
            }
            ServerError::Http {
                method,
                status,
                url,
                body,
            } => {
                write!(f, "{method} {url} failed with HTTP {status}")?;
                if !body.is_empty() {
                    write!(f, ": {body}")?;
                }
                Ok(())
            }
            ServerError::Rejected { method, url, body } => {
                write!(
                    f,
                    "{method} {url} answered success status but not success: {body:?}"
                )
            }
            ServerError::UnsupportedCharset(charset) => write!(
                f,
                "response charset {charset:?} is not supported; entity XML must be UTF-8"
            ),
            ServerError::InvalidUtf8 { at } => {
                write!(f, "response declared UTF-8 but is invalid at byte {at}")
            }
            ServerError::InvalidResponse { method, url, why } => {
                write!(f, "{method} {url} returned an invalid response: {why}")
            }
            ServerError::ResponseTooLarge { method, url, limit } => write!(
                f,
                "{method} {url} returned more than {limit} bytes, which twaco does not read; narrow the request (export fewer entities) or download the file another way"
            ),
        }
    }
}

impl std::error::Error for ServerError {}

struct Response {
    status: u16,
    content_type: Option<String>,
    body: Vec<u8>,
}

/// Whether an Exporter answer holds a MediaEntity element rather than only the empty collection.
fn holds_media_entity(body: &[u8]) -> bool {
    scan::tokenize(body)
        .is_ok_and(|tokens| scan::find_tag(&tokens, body, "MediaEntity", 0, tokens.len()).is_some())
}

/// Validate a response's encoding, and turn a non-2xx into an error carrying the server's own
/// explanation, which is where ThingWorx puts the useful part of a failure.
fn checked(
    secrets: &[Secret],
    method: Method,
    url: String,
    response: Response,
) -> Result<Vec<u8>, ServerError> {
    // Read the status before the charset: an error page in another encoding must still arrive
    // as `Http`, so callers can tell a 404 or a 406 from a body they cannot decode.
    if !(200..300).contains(&response.status) {
        return checked_bytes(secrets, method, url, response);
    }
    validate_charset(response.content_type.as_deref(), &response.body)
        .map_err(|error| error.scrubbed(secrets))?;
    Ok(response.body)
}

/// `checked` for a file's bytes, which are not text whatever the response's charset says: the
/// server labels a repository PNG `UTF-8`. Only an error body is read as text.
///
/// This is the one guard for an error body, so every caller gets it. A scrub finds a secret by
/// text match, and a body in another encoding hides one: UTF-16 holds NUL bytes between letters.
/// The body stays out of the error when it declares a charset other than UTF-8, holds a NUL byte
/// or is not valid UTF-8. The error then names the byte count instead.
fn checked_bytes(
    secrets: &[Secret],
    method: Method,
    url: String,
    response: Response,
) -> Result<Vec<u8>, ServerError> {
    if !(200..300).contains(&response.status) {
        let declared = declared_charset(response.content_type.as_deref())
            .filter(|charset| !is_utf8_name(charset));
        let text = match (&declared, std::str::from_utf8(&response.body)) {
            (None, Ok(text)) if !text.contains('\0') => excerpt(&scrub(secrets, text)),
            _ => {
                let charset = declared
                    .map(|charset| format!("charset {charset}"))
                    .unwrap_or_else(|| "not UTF-8 text".to_string());
                scrub(
                    secrets,
                    &format!("body not shown: {charset}, {} bytes", response.body.len()),
                )
            }
        };
        return Err(ServerError::Http {
            method,
            status: response.status,
            url: scrub(secrets, &url),
            body: text,
        });
    }
    Ok(response.body)
}

/// Every shape in which a server might echo this profile's credentials back in an error page: the
/// password, the app key and any secret-looking profile value as given, JSON-escaped and
/// percent-encoded, and `user:password` and the Basic token twaco sends. Longest first, so a long
/// form is replaced before a shorter one it contains.
fn secrets_of(profile: &Profile) -> Vec<Secret> {
    let mut raw: Vec<&str> = vec![profile.password.expose()];
    // An address may carry its own `user:secret`; the server can echo it in a reply.
    if let Some(credentials) = super::profile::url_credentials(&profile.url) {
        raw.push(credentials);
        raw.extend(credentials.split_once(':').map(|(_, secret)| secret));
    }
    raw.extend(profile.app_key.as_ref().map(Secret::expose));
    for (key, value) in &profile.extra {
        if super::redact::is_secret_key(key) {
            raw.extend(value.as_str());
        }
    }
    let mut forms: Vec<Secret> = Vec::new();
    for secret in raw.into_iter().filter(|secret| !secret.is_empty()) {
        forms.push(Secret::from(secret));
        let json = Secret::new(serde_json::to_string(secret).expect("a string serialises"));
        forms.push(Secret::from(json.expose().trim_matches('"')));
        forms.push(Secret::new(encode_path_segment(secret)));
    }
    if !profile.password.is_empty() {
        let pair = user_password(profile);
        forms.push(base64_secret(pair.expose().as_bytes()));
        forms.push(pair);
    }
    forms.retain(|form| !form.is_empty());
    forms.sort_by(|a, b| a.expose().cmp(b.expose()));
    forms.dedup();
    forms.sort_by_key(|form| std::cmp::Reverse(form.expose().len()));
    forms
}

/// `user:password`, as Basic authentication encodes it.
fn user_password(profile: &Profile) -> Secret {
    let password = profile.password.expose();
    let mut pair = Secret::with_capacity(profile.username.len() + 1 + password.len());
    pair.push_str(&profile.username);
    pair.push_str(":");
    pair.push_str(password);
    pair
}

/// Every string in `value` scrubbed, keys too: a secret written with JSON escapes such as
/// `a` passes the scrub of the raw text and only shows once it is parsed.
fn scrub_strings(secrets: &[Secret], value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => *text = scrub(secrets, text),
        serde_json::Value::Array(items) => {
            for item in items {
                scrub_strings(secrets, item);
            }
        }
        serde_json::Value::Object(fields) => {
            *fields = std::mem::take(fields)
                .into_iter()
                .map(|(key, mut item)| {
                    scrub_strings(secrets, &mut item);
                    (scrub(secrets, &key), item)
                })
                .collect();
        }
        _ => {}
    }
}

/// Secrets shorter than this many bytes are scrubbed only as whole words, so a short password
/// does not mangle the server's prose. A server echoes a credential whole, not inside a word.
const SCRUB_WHOLE_WORD_BELOW: usize = 8;

/// `text` with every secret replaced by `<redacted>`.
fn scrub(secrets: &[Secret], text: &str) -> String {
    super::redact::redact(text, secrets, SCRUB_WHOLE_WORD_BELOW)
}

/// WARNING: Remove secrets before the cut. A cut through a secret leaves a prefix that the
/// scrubber no longer recognises.
///
/// At most 4096 bytes of a server message, cut on a character boundary: slicing a multi-byte
/// character in half panics.
fn excerpt(text: &str) -> String {
    let text = text.trim();
    let mut cut = text.len().min(4096);
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text[..cut].to_string()
}

/// A multipart boundary that does not occur in the payload. Time and process id make it
/// unpredictable enough for a delimiter, and the loop makes a collision impossible rather than
/// unlikely: a boundary inside the payload would cut the uploaded file short.
fn boundary_for(payload: &[u8]) -> String {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    boundary_from(seed ^ u128::from(std::process::id()), payload)
}

fn boundary_from(seed: u128, payload: &[u8]) -> String {
    let mut attempt = 0u32;
    loop {
        let boundary = format!("twaco-{seed:x}-{attempt}");
        if !payload
            .windows(boundary.len())
            .any(|window| window == boundary.as_bytes())
        {
            return boundary;
        }
        attempt += 1;
    }
}

/// One `file` field, which is the only name the Importer accepts, carrying the bytes untouched.
fn multipart(boundary: &str, file_name: &str, payload: &[u8]) -> Vec<u8> {
    // A quote or line break in the filename would end the header early.
    let file_name: String = file_name
        .chars()
        .map(|c| {
            if c == '"' || c == '\r' || c == '\n' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut body = Vec::with_capacity(payload.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: text/xml\r\n\r\n");
    body.extend_from_slice(payload);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Bytes a URL path segment escapes: everything but RFC 3986's unreserved `A-Z a-z 0-9 - . _ ~`.
const PATH_SEGMENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Percent-encode one complete URL path segment, retaining only RFC 3986 unreserved bytes.
pub(crate) fn encode_path_segment(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, PATH_SEGMENT).to_string()
}

fn is_utf8_name(charset: &str) -> bool {
    charset.eq_ignore_ascii_case("utf-8") || charset.eq_ignore_ascii_case("utf8")
}

/// The `charset` parameter of a `Content-Type`, if it has one.
fn declared_charset(content_type: Option<&str>) -> Option<String> {
    content_type?.split(';').skip(1).find_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches(['"', '\'']).to_string())
    })
}

fn validate_charset(content_type: Option<&str>, body: &[u8]) -> Result<(), ServerError> {
    if let Some(content_type) = content_type {
        for parameter in content_type.split(';').skip(1) {
            let Some((name, value)) = parameter.split_once('=') else {
                continue;
            };
            if name.trim().eq_ignore_ascii_case("charset") {
                let charset = value.trim().trim_matches(['"', '\'']);
                if !charset.eq_ignore_ascii_case("utf-8") && !charset.eq_ignore_ascii_case("utf8") {
                    return Err(ServerError::UnsupportedCharset(charset.to_string()));
                }
            }
        }
    }
    std::str::from_utf8(body)
        .map(|_| ())
        .map_err(|error| ServerError::InvalidUtf8 {
            at: error.valid_up_to(),
        })
}

/// Base64 of a credential, written straight into a buffer of the final size.
fn base64_secret(bytes: &[u8]) -> Secret {
    use base64::Engine;
    let engine = base64::engine::general_purpose::STANDARD;
    let size = base64::encoded_len(bytes.len(), true).expect("a credential is not that long");
    let mut out = vec![0; size];
    let written = engine
        .encode_slice(bytes, &mut out)
        .expect("the buffer has the encoded size");
    let mut secret = Secret::with_capacity(written);
    secret.push_str(std::str::from_utf8(&out[..written]).expect("base64 is ASCII"));
    zeroize::Zeroize::zeroize(&mut out);
    secret
}

/// Counts what is written to it, to size a buffer before anything secret is put in one.
struct ByteCount(usize);

impl std::io::Write for ByteCount {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Send one request and read the whole answer.
///
/// Logs one `debug` event per request: method, scrubbed URL, status, byte counts and duration.
/// Never log `headers` or a body. `secrets` scrubs the URL and the failure text first.
fn transport_with_timeout(
    secrets: &[Secret],
    agent: &ureq::Agent,
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout: Option<Duration>,
) -> Result<Response, ServerError> {
    let started = std::time::Instant::now();
    let logged_url = || scrub(secrets, &super::profile::hide_url_credentials(url));
    let attempt = || {
        send(
            agent,
            method,
            url,
            headers,
            body,
            timeout,
            BodyLimits::DEFAULT,
        )
    };
    let mut result = attempt();
    if method == Method::Get && matches!(result, Err(Failure { retry: true, .. })) {
        tracing::debug!(url = %logged_url(), "server read failed; trying it once more");
        std::thread::sleep(GET_RETRY_PAUSE);
        result = attempt();
    }
    let result = result.map_err(|failure| failure.error.scrubbed(secrets));
    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match &result {
        Ok(response) => tracing::debug!(
            %method,
            url = %logged_url(),
            status = response.status,
            request_bytes = body.map_or(0, <[u8]>::len),
            response_bytes = response.body.len(),
            elapsed_ms,
            "server request"
        ),
        Err(error) => tracing::debug!(
            %method,
            url = %logged_url(),
            why = %error,
            elapsed_ms,
            "server request failed"
        ),
    }
    result
}

/// A failed request, and whether repeating it is worth it: only when the connection failed
/// before a request reached the server. A timeout is not repeated, as it would double the wait.
struct Failure {
    error: ServerError,
    retry: bool,
}

/// Tell whether a request failed for want of a connection, so it can be sent once more.
fn worth_retrying(error: &ureq::Error) -> bool {
    use std::io::ErrorKind;
    match error {
        ureq::Error::ConnectionFailed => true,
        ureq::Error::Io(error) => matches!(
            error.kind(),
            ErrorKind::ConnectionRefused
                | ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
                | ErrorKind::UnexpectedEof
        ),
        _ => false,
    }
}

fn send(
    agent: &ureq::Agent,
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout: Option<Duration>,
    limits: BodyLimits,
) -> Result<Response, Failure> {
    let unreachable = |error: ureq::Error| Failure {
        retry: worth_retrying(&error),
        error: match error {
            ureq::Error::BadUri(why) => ServerError::InvalidUrl(why),
            error => ServerError::Transport {
                method,
                url: url.to_string(),
                why: error.to_string(),
            },
        },
    };
    let mut response = match method {
        Method::Get => {
            let mut request = agent.get(url);
            if let Some(timeout) = timeout {
                request = request.config().timeout_global(Some(timeout)).build();
            }
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            request.call().map_err(unreachable)?
        }
        Method::Post => {
            let mut request = agent.post(url);
            if let Some(timeout) = timeout {
                request = request.config().timeout_global(Some(timeout)).build();
            }
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            request
                .send(body.unwrap_or_default())
                .map_err(unreachable)?
        }
        Method::Delete => {
            let mut request = agent.delete(url);
            if let Some(timeout) = timeout {
                request = request.config().timeout_global(Some(timeout)).build();
            }
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            request.call().map_err(unreachable)?
        }
    };
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let limit = limits.for_status(status);
    let body = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|error| Failure {
            error: match error {
                ureq::Error::BodyExceedsLimit(limit) => ServerError::ResponseTooLarge {
                    method,
                    url: url.to_string(),
                    limit,
                },
                error => ServerError::Transport {
                    method,
                    url: url.to_string(),
                    why: error.to_string(),
                },
            },
            retry: false,
        })?;
    Ok(Response {
        status,
        content_type,
        body,
    })
}

impl Coded for ServerError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidUrl(_) => ErrorCode::InvalidArguments,
            Self::Transport { .. } => ErrorCode::ServerUnreachable,
            Self::Http { .. }
            | Self::Rejected { .. }
            | Self::UnsupportedCharset(_)
            | Self::InvalidUtf8 { .. }
            | Self::InvalidResponse { .. }
            | Self::ResponseTooLarge { .. } => ErrorCode::ServerError,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_empty_exporter_collection_holds_no_media_entity() {
        let empty =
            b"<?xml version=\"1.0\"?><Entities majorVersion=\"10\"><MediaEntities/></Entities>";
        assert!(!super::holds_media_entity(empty));
        let one = b"<Entities><MediaEntities><MediaEntity name=\"Acme.Logo_MD\"><content/></MediaEntity></MediaEntities></Entities>";
        assert!(super::holds_media_entity(one));
    }

    use super::*;

    /// A request URL carries an entity name, and a person can type a secret into one. Each error
    /// kind the client builds around such a URL must hide every form of every secret.
    #[test]
    fn a_secret_in_the_request_url_never_reaches_an_error_message() {
        let password = "pw-7f3a9c1e5b";
        let app_key = "appkey-4d8e2b6f0a";
        let profile_for = |url: String| Profile {
            url,
            username: "user".to_string(),
            password: password.into(),
            app_key: Some(app_key.into()),
            sdk: None,
            extra: Default::default(),
        };
        let secrets = secrets_of(&profile_for(String::new()));
        let key = EntityKey::new("Things", format!("Acme.{app_key}.{password}")).unwrap();
        let assert_clean = |error: ServerError| {
            let text = format!("{error} {error:?}");
            for secret in &secrets {
                assert!(!text.contains(secret.expose()), "{secret:?} in {text}");
            }
        };

        // Transport: the server hangs up without answering, however often the read is tried.
        // The port stays held, so no other test's server can take it and answer the retry. The
        // thread is not joined: whether the read is retried depends on how the platform reports
        // the hang-up, so it cannot know how many connections to wait for.
        let hangs_up = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = hangs_up.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in hangs_up.incoming() {
                drop(stream);
            }
        });
        let client = Client::new(profile_for(format!("http://{address}/Thingworx/")));
        let error = client.fetch_entity(&key).unwrap_err();
        assert!(matches!(error, ServerError::Transport { .. }), "{error}");
        assert_clean(error);

        // Http: the server answers an error status.
        let (url, server) = serve_once("500 Internal Server Error", "no");
        let error = Client::new(profile_for(url))
            .fetch_entity(&key)
            .unwrap_err();
        server.join().unwrap();
        assert!(matches!(error, ServerError::Http { .. }), "{error}");
        assert_clean(error);

        // InvalidResponse: a success status with a body that is not JSON.
        let (url, server) = serve_once("200 OK", "not json");
        let error = Client::new(profile_for(url))
            .fetch_entity_json(&key)
            .unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(error, ServerError::InvalidResponse { .. }),
            "{error}"
        );
        assert_clean(error);
    }

    /// The charset name comes from the server's header, so a server can echo a secret there.
    #[test]
    fn a_secret_in_a_response_charset_never_reaches_an_error_message() {
        let secrets = vec![Secret::from("pw-7f3a9c1e5b")];
        let response = Response {
            status: 200,
            content_type: Some("text/xml; charset=pw-7f3a9c1e5b".to_string()),
            body: b"<x/>".to_vec(),
        };
        let error = checked(&secrets, Method::Get, "http://h/T".to_string(), response).unwrap_err();
        assert!(
            matches!(error, ServerError::UnsupportedCharset(_)),
            "{error}"
        );
        let text = format!("{error} {error:?}");
        assert!(!text.contains("pw-7f3a9c1e5b"), "{text}");
    }

    /// An error body is cut to 4096 bytes. A secret across the cut must not leave a prefix.
    #[test]
    fn a_secret_across_the_body_cut_never_reaches_an_error_message() {
        let secret = "pw-7f3a9c1e5b";
        let secrets = vec![Secret::from(secret)];
        let body = format!("{}{secret}", "x".repeat(4096 - 6));
        let response = Response {
            status: 500,
            content_type: Some("text/plain".to_string()),
            body: body.into_bytes(),
        };
        let error = checked(&secrets, Method::Get, "http://h/T".to_string(), response).unwrap_err();
        let text = format!("{error} {error:?}");
        assert!(!text.contains(&secret[..6]), "{}", &text[text.len() - 80..]);
    }

    #[test]
    fn credentials_written_into_the_address_never_reach_an_error_message() {
        let url = "https://alice:s3cretToken@twx.example/Thingworx/Things/T".to_string();
        for error in [
            ServerError::Http {
                method: Method::Get,
                status: 500,
                url: url.clone(),
                body: "failed for https://alice:s3cretToken@twx.example/".to_string(),
            },
            ServerError::Transport {
                method: Method::Get,
                url: url.clone(),
                why: format!("connection to {url} timed out"),
            },
        ] {
            let text = error.to_string();
            assert!(
                !text.contains("s3cretToken") && !text.contains("alice"),
                "{text}"
            );
            assert!(text.contains("https://***@twx.example/Thingworx"), "{text}");
            let debug = format!("{error:?}");
            assert!(!debug.contains("s3cretToken"), "{debug}");
        }
        let profile = Profile {
            url: "https://alice:s3cretToken@twx.example/Thingworx/".to_string(),
            username: "u".to_string(),
            password: "p".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        };
        assert!(secrets_of(&profile)
            .iter()
            .any(|secret| secret.expose() == "s3cretToken"));
    }

    #[test]
    fn entity_and_service_names_are_encoded_as_whole_segments() {
        assert_eq!(encode_path_segment("A/B service"), "A%2FB%20service");
        assert_eq!(encode_path_segment("Café.Thing"), "Caf%C3%A9.Thing");
        assert_eq!(encode_path_segment("name?x=1"), "name%3Fx%3D1");
    }

    #[test]
    fn response_charset_is_honoured_and_non_utf8_is_named() {
        validate_charset(Some("text/xml; charset=UTF-8"), "café".as_bytes()).unwrap();
        assert!(matches!(
            validate_charset(Some("text/xml; charset=ISO-8859-1"), b"plain"),
            Err(ServerError::UnsupportedCharset(name)) if name == "ISO-8859-1"
        ));
        assert!(matches!(
            validate_charset(Some("text/xml"), &[0xff]),
            Err(ServerError::InvalidUtf8 { .. })
        ));
    }

    /// A key-only profile signs every request in with `appKey` and sends no Basic header; one
    /// with a username and password keeps Basic even when it also holds a key.
    #[test]
    fn a_key_only_profile_signs_in_with_the_app_key_and_a_full_one_keeps_basic() {
        let head = |username: &str, password: &str| {
            let (url, server) = serve_once("200 OK", "success");
            Client::new(Profile {
                url,
                username: username.to_string(),
                password: password.into(),
                app_key: Some("ak-5f1e9c".into()),
                sdk: None,
                extra: Default::default(),
            })
            .import_entity("T.xml", b"<Entities/>")
            .unwrap();
            let request = server.join().unwrap();
            let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
            text[..text.find("\r\n\r\n").unwrap()].to_string()
        };
        let key_only = head("", "");
        assert!(key_only.contains("\r\nappkey: ak-5f1e9c"), "{key_only}");
        assert!(!key_only.contains("authorization:"), "{key_only}");
        let both = head("user", "pass");
        assert!(both.contains("authorization: basic dxnlcjpwyxnz"), "{both}");
        assert!(!both.contains("appkey:"), "{both}");
    }

    /// A key-only import names the key's user as the server reports it; a server that will not
    /// say leaves the import with no account, so no other user's log line is taken for its reason.
    #[test]
    fn a_key_only_import_runs_as_the_user_the_server_names() {
        let key_only = |url: String| {
            Client::new(Profile {
                url,
                username: String::new(),
                password: Secret::default(),
                app_key: Some("ak-5f1e9c".into()),
                sdk: None,
                extra: Default::default(),
            })
        };
        let (url, server) = serve_once(
            "200 OK",
            r#"{"rows":[{"result":"kiosk"}],"dataShape":{"fieldDefinitions":{}}}"#,
        );
        let client = key_only(url);
        assert_eq!(client.import_account(), Some("kiosk"));
        let request = String::from_utf8_lossy(&server.join().unwrap()).into_owned();
        assert!(
            request.starts_with(
                "POST /Thingworx/Resources/CurrentSessionInfo/Services/GetCurrentUser "
            ),
            "{request}"
        );
        // Asked once: a second failure reuses the answer, with no server to ask.
        assert_eq!(client.import_account(), Some("kiosk"));

        let (url, server) = serve_once("403 Forbidden", "");
        assert_eq!(key_only(url).import_account(), None);
        server.join().unwrap();

        // A Basic profile is its own account, and nothing is asked.
        assert_eq!(
            client_for("http://127.0.0.1:1/Thingworx".into()).import_account(),
            Some("user")
        );
    }

    #[test]
    fn a_rejected_app_key_is_never_echoed() {
        let (url, server) = serve_once("401 Unauthorized", "bad key ak-5f1e9c denied");
        let error = Client::new(Profile {
            url,
            username: String::new(),
            password: Secret::default(),
            app_key: Some("ak-5f1e9c".into()),
            sdk: None,
            extra: Default::default(),
        })
        .check_script("")
        .unwrap_err()
        .to_string();
        server.join().unwrap();
        assert!(!error.contains("ak-5f1e9c"), "{error}");
        assert!(error.contains("401"), "{error}");
    }

    #[test]
    fn basic_auth_encoding_is_correct() {
        assert_eq!(
            base64_secret(b"user:password").expose(),
            "dXNlcjpwYXNzd29yZA=="
        );
    }

    #[test]
    fn only_a_failed_connection_is_worth_a_second_read() {
        use std::io::{Error, ErrorKind};

        assert!(super::worth_retrying(&ureq::Error::ConnectionFailed));
        assert!(super::worth_retrying(&ureq::Error::Io(Error::from(
            ErrorKind::ConnectionReset
        ))));
        assert!(super::worth_retrying(&ureq::Error::Io(Error::from(
            ErrorKind::ConnectionRefused
        ))));
        assert!(!super::worth_retrying(&ureq::Error::Timeout(
            ureq::Timeout::Global
        )));
        assert!(!super::worth_retrying(&ureq::Error::Timeout(
            ureq::Timeout::Connect
        )));
        assert!(!super::worth_retrying(&ureq::Error::HostNotFound));
        assert!(!super::worth_retrying(&ureq::Error::Io(Error::from(
            ErrorKind::PermissionDenied
        ))));
    }

    #[test]
    fn get_sends_required_headers_and_surfaces_the_error_body() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..read]);
                if read == 0 || request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(request).unwrap();
            let headers = request.to_ascii_lowercase();
            assert!(request.starts_with("GET /Thingworx/Things/A%20B%20Thing HTTP/1.1"));
            assert!(headers.contains("accept: text/xml"));
            assert!(headers.contains("content-type: application/json"));
            assert!(headers.contains("x-xsrf-token: twx-xsrf-token-value"));
            assert!(headers.contains("x-requested-with: xmlhttprequest"));
            assert!(headers.contains("authorization: basic dxnlcjpwyxnz"));
            let body = "server says no";
            write!(
                stream,
                "HTTP/1.1 418 Teapot\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let client = Client::new(Profile {
            url: format!("http://{address}/Thingworx/"),
            username: "user".to_string(),
            password: "pass".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        let error = client
            .fetch_entity(&EntityKey::new("Things", "A B Thing").unwrap())
            .unwrap_err()
            .to_string();
        assert!(error.contains("HTTP 418"));
        assert!(error.contains("server says no"));
        server.join().unwrap();
    }

    #[test]
    fn notification_inventory_uses_collection_gets_and_resolves_project_ownership() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for (path, body) in [
                (
                    "NotificationContents",
                    r#"{"rows":[{"name":"Acme.Email"}]}"#,
                ),
                (
                    "NotificationContents/Acme.Email",
                    r#"{"name":"Acme.Email","projectName":"Acme"}"#,
                ),
                (
                    "NotificationDefinitions",
                    r#"{"rows":[{"name":"Acme.Started","projectName":"Acme"}]}"#,
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                loop {
                    let mut buffer = [0u8; 4096];
                    let read = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..read]);
                    if read == 0 || request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                assert!(String::from_utf8(request)
                    .unwrap()
                    .starts_with(&format!("GET /Thingworx/{path} HTTP/1.1")));
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let client = Client::new(Profile {
            url: format!("http://{address}/Thingworx"),
            username: "user".into(),
            password: "pass".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        for collection in ["NotificationContents", "NotificationDefinitions"] {
            let rows = crate::core::push::Remote::collection_entities(&client, collection).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["projectName"], "Acme");
        }
        server.join().unwrap();
    }

    #[test]
    fn a_long_error_body_is_cut_on_a_character_boundary() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer).unwrap();
            // 4095 ASCII bytes then a two-byte character straddling byte 4096.
            let body = format!("{}é tail", "a".repeat(4095));
            write!(
                stream,
                "HTTP/1.1 500 Error\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let client = Client::new(Profile {
            url: format!("http://{address}/Thingworx/"),
            username: "user".to_string(),
            password: "pass".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        let error = client
            .fetch_entity(&EntityKey::new("Things", "T").unwrap())
            .unwrap_err()
            .to_string();
        assert!(error.contains("HTTP 500"));
        assert!(!error.contains('é'));
        server.join().unwrap();
    }

    /// Accept one request, read it whole (headers and a Content-Length body), answer with
    /// `status` and `reply`, and hand the raw request back.
    fn serve_once(
        status: &'static str,
        reply: &'static str,
    ) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        serve_raw(status, "text/plain; charset=utf-8", reply.as_bytes())
    }

    /// `serve_once` with the reply's `Content-Type` and bytes given, for a body that is not UTF-8.
    fn serve_raw(
        status: &'static str,
        content_type: &'static str,
        reply: &'static [u8],
    ) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 8192];
            let header_end = loop {
                let read = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..read]);
                if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                assert!(read > 0, "connection closed before the headers ended");
            };
            let head = String::from_utf8_lossy(&request[..header_end]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map(|value| value.trim().parse::<usize>().unwrap())
                .unwrap_or(0);
            while request.len() < header_end + length {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "connection closed before the body ended");
                request.extend_from_slice(&buffer[..read]);
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            )
            .unwrap();
            stream.write_all(reply).unwrap();
            request
        });
        (format!("http://{address}/Thingworx/"), handle)
    }

    /// A response over the limit stops the read and names the method, the scrubbed URL and the
    /// limit. A small error body under its own limit still reads. The limit is a parameter of
    /// `send`, so the test needs no gigabyte body.
    #[test]
    fn a_response_over_the_size_limit_is_refused_with_its_own_error() {
        let agent = Client::new(Profile {
            url: "http://127.0.0.1/".into(),
            username: "u".into(),
            password: "pw-secret-1".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        })
        .agent;
        let limits = BodyLimits {
            success: 16,
            error: 8,
        };
        let get = |status: &'static str, reply: &'static str| {
            let (url, server) = serve_once(status, reply);
            let result = send(&agent, Method::Get, &url, &[], None, None, limits);
            server.join().unwrap();
            (url, result)
        };

        let (url, result) = get("200 OK", "0123456789abcdefXYZ");
        let error = result.err().expect("a 19 byte body is over 16").error;
        let ServerError::ResponseTooLarge {
            method,
            url: reported,
            limit,
        } = &error
        else {
            panic!("expected ResponseTooLarge, got {error:?}");
        };
        assert_eq!((*method, reported, *limit), (Method::Get, &url, 16));
        let text = error.to_string();
        assert!(
            text.contains("16 bytes") && text.contains("narrow"),
            "{text}"
        );

        // An error status uses the smaller limit.
        let (_, result) = get("500 Internal Server Error", "0123456789");
        assert!(matches!(
            result.err().unwrap().error,
            ServerError::ResponseTooLarge { limit: 8, .. }
        ));

        // A body under the limit reads in full.
        let (_, result) = get("200 OK", "0123456789abcde");
        assert_eq!(result.ok().unwrap().body, b"0123456789abcde");
    }

    /// The request URL can carry a secret (an entity name or a parameter), so an oversize error
    /// shows the URL scrubbed.
    #[test]
    fn a_response_over_the_size_limit_scrubs_a_credential_in_the_url() {
        let secret = "pw-secret-12345";
        let agent = Client::new(Profile {
            url: "http://127.0.0.1/".into(),
            username: "u".into(),
            password: secret.into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        })
        .agent;
        let (base, server) = serve_once("200 OK", "0123456789abcdefXYZ");
        let url = format!("{base}Things/{secret}/Services");
        let limits = BodyLimits {
            success: 16,
            error: 8,
        };
        let failure = send(&agent, Method::Get, &url, &[], None, None, limits)
            .err()
            .expect("a 19 byte body is over 16");
        server.join().unwrap();
        // The raw error still holds the secret, so the scrub is what removes it.
        assert!(format!("{:?}", failure.error).contains(secret));
        let error = failure.error.scrubbed(&[Secret::from(secret)]);
        let ServerError::ResponseTooLarge { url: reported, .. } = &error else {
            panic!("expected ResponseTooLarge, got {error:?}");
        };
        assert!(reported.contains("<redacted>"), "{reported}");
        assert!(!error.to_string().contains(secret), "{error}");
    }

    /// The public request path returns the error to callers, so the credential must be gone from
    /// the error they receive, not only from the scrub helper.
    #[test]
    fn a_failed_request_returns_an_error_without_the_credential_in_its_url() {
        let secret = "pw-secret-67890";
        // A closed port makes the request fail before any response, with the URL in the error.
        let closed = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let client = Client::new(Profile {
            url: format!("http://127.0.0.1:{closed}/Thingworx"),
            username: "u".into(),
            password: secret.into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        let error = client
            .fetch_web_file(&format!("Things/{secret}/Services"))
            .unwrap_err();
        assert!(
            matches!(&error, ServerError::Transport { .. }),
            "expected a transport failure, got {error:?}"
        );
        assert!(!format!("{error:?}").contains(secret), "{error:?}");
        assert!(!error.to_string().contains(secret), "{error}");
        assert!(error.to_string().contains("<redacted>"), "{error}");
    }

    /// The public request path returns an oversize error to callers. The URL can carry a secret,
    /// so the error they receive must hold the URL scrubbed, not only the helper's result.
    #[test]
    fn an_oversize_error_body_returns_an_error_without_the_credential_in_its_url() {
        use std::io::{Read, Write};
        let secret = "pw-secret-24680";
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 8192];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "connection closed before the headers ended");
                request.extend_from_slice(&buffer[..read]);
            }
            let body = vec![b'e'; 1024 * 1024 + 4096];
            let head = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            // The client stops reading at the limit, so the write may fail. That is expected.
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        let client = Client::new(Profile {
            url: format!("http://{address}/Thingworx"),
            username: "u".into(),
            password: secret.into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        let error = client
            .fetch_web_file(&format!("Things/{secret}/Services"))
            .unwrap_err();
        server.join().unwrap();
        let ServerError::ResponseTooLarge { url, limit, .. } = &error else {
            panic!("expected ResponseTooLarge, got {error:?}");
        };
        assert_eq!(*limit, MAX_ERROR_BODY_BYTES);
        assert!(url.contains("<redacted>"), "{url}");
        assert!(!format!("{error:?}").contains(secret), "{error:?}");
        assert!(!error.to_string().contains(secret), "{error}");
    }

    /// A refused install answers 406 with its report, which is read, and scrubbed like any error.
    #[test]
    fn an_upload_406_report_is_read_and_scrubbed() {
        let (url, server) = serve_once(
            "406 Not Acceptable",
            r#"{"rows":[{"install":{"rows":[{"extensionReportStatus":1,"reportMessage":"user pass refused"}]}}]}"#,
        );
        let report = client_for(url)
            .upload_extension("p.zip", b"zip", false)
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            report["rows"][0]["install"]["rows"][0]["reportMessage"],
            "user <redacted> refused"
        );
        // Written with a JSON escape, the secret only shows once parsed.
        let (url, server) = serve_once(
            "200 OK",
            r#"{"rows":[{"install":{"rows":[{"extensionReportStatus":0,"reportMessage":"user pass ok"}]}}]}"#,
        );
        let report = client_for(url)
            .upload_extension("p.zip", b"zip", false)
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            report["rows"][0]["install"]["rows"][0]["reportMessage"],
            "user <redacted> ok"
        );
        let (url, server) = serve_once("406 Not Acceptable", "not a report");
        let error = client_for(url)
            .upload_extension("p.zip", b"zip", false)
            .unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(error, ServerError::Http { status: 406, .. }),
            "{error}"
        );
    }

    fn client_for(url: String) -> Client {
        Client::new(Profile {
            url,
            username: "user".to_string(),
            password: "pass".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        })
    }

    fn profile_with(password: &str, app_key: Option<&str>) -> Profile {
        Profile {
            url: "http://127.0.0.1:1/Thingworx".to_string(),
            username: "user".to_string(),
            password: password.into(),
            app_key: app_key.map(Secret::from),
            sdk: None,
            extra: Default::default(),
        }
    }

    /// Replacing `pass` inside `bypass` would mangle a message without protecting anything, so a
    /// short secret goes only where it stands alone; a long one goes wherever it is.
    #[test]
    fn a_short_secret_is_scrubbed_as_a_whole_word_and_a_long_one_anywhere() {
        let short = secrets_of(&profile_with("pass", None));
        assert_eq!(
            scrub(&short, "bypass the pass; pass=pass! passing"),
            "bypass the <redacted>; <redacted>=<redacted>! passing"
        );
        let long = secrets_of(&profile_with("correct-horse-battery", None));
        assert_eq!(
            scrub(&long, "x correct-horse-battery-staple y"),
            "x <redacted>-staple y"
        );
    }

    /// A client is `Debug`, and it holds every form of every secret for scrubbing; none of them
    /// may show.
    #[test]
    fn a_client_debug_shows_no_secret() {
        let client = Client::new(profile_with("correct-horse-battery", Some("ak-77aa")));
        let shown = format!("{client:?}");
        for secret in &client.secrets {
            assert!(!shown.contains(secret.expose()), "{shown}");
        }
        assert!(!client.secrets.is_empty());
    }

    #[test]
    fn a_profile_without_secrets_scrubs_nothing() {
        let none = secrets_of(&profile_with("", None));
        assert!(none.is_empty(), "{none:?}");
        assert_eq!(scrub(&none, "user: and a message"), "user: and a message");
    }

    /// Only an error is scrubbed. A successful body is data (an entity export may well contain a
    /// string equal to the password) and rewriting it would corrupt what is returned.
    #[test]
    fn a_successful_response_is_returned_exactly() {
        let (url, server) =
            serve_once("200 OK", "<Entities>pass dXNlcjpwYXNz user:pass</Entities>");
        let mut profile = profile_with("pass", None);
        profile.url = url;
        let client = Client::new(profile);
        let body = client
            .fetch_entity(&EntityKey::new("Things", "T").unwrap())
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            body,
            b"<Entities>pass dXNlcjpwYXNz user:pass</Entities>".to_vec()
        );
    }

    /// A server that drops the first connection of each request, then answers the second.
    fn drops_first_then_answers(
        answer: &'static str,
    ) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let accepted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&accepted);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buffer = [0u8; 8192];
                let _ = stream.read(&mut buffer);
                let n = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if n.is_multiple_of(2) {
                    // Closed without a response, as a reset under load is.
                    drop(stream);
                    continue;
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        (format!("http://{address}/Thingworx/"), accepted)
    }

    #[test]
    fn a_dropped_read_is_tried_once_more_and_a_dropped_write_never() {
        let (url, accepted) = drops_first_then_answers("<Entities/>");
        let body = client_for(url)
            .fetch_entity(&EntityKey::new("Things", "T").unwrap())
            .unwrap();
        assert_eq!(body, b"<Entities/>");
        assert_eq!(accepted.load(std::sync::atomic::Ordering::SeqCst), 2);

        let (url, accepted) = drops_first_then_answers("ok");
        let error = client_for(url)
            .import_entity("T.xml", b"<Entities/>")
            .unwrap_err();
        assert!(matches!(error, ServerError::Transport { .. }), "{error}");
        assert_eq!(
            accepted.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "an import may have arrived, so it is not sent again"
        );
    }

    /// A server, or a proxy in front of one, can reflect the request in its error page. Whatever
    /// it reflects, the credentials must not come out of twaco again: not as given, not escaped for
    /// JSON or a URL, not as the Basic token twaco sent.
    #[test]
    fn credentials_a_server_echoes_in_an_error_are_not_printed() {
        let password = "p\"a'ss\\w\u{f6}rd#1";
        let app_key = "ak-4f9c1d2e-7b3a";
        let token = base64_secret(format!("user:{password}").as_bytes());
        let token = token.expose();
        let escaped = serde_json::to_string(password).unwrap();
        let encoded = encode_path_segment(password);
        let reply: &'static str = Box::leak(
            format!(
                "denied user=user password={password} json={escaped} url={encoded} \
                 appKey={app_key} Authorization: Basic {token}"
            )
            .into_boxed_str(),
        );
        let (url, server) = serve_once("401 Unauthorized", reply);
        let client = Client::new(Profile {
            url,
            username: "user".to_string(),
            password: password.into(),
            app_key: Some(app_key.into()),
            sdk: None,
            extra: Default::default(),
        });
        let error = client
            .fetch_entity(&EntityKey::new("Things", "T").unwrap())
            .unwrap_err();
        server.join().unwrap();
        let shown = format!("{error} | {error:?}");
        for (what, secret) in [
            ("the password", password.to_string()),
            (
                "the password, JSON-escaped",
                escaped.trim_matches('"').to_string(),
            ),
            ("the password, percent-encoded", encoded),
            ("the app key", app_key.to_string()),
            ("the Basic token", token.to_string()),
        ] {
            assert!(!shown.contains(&secret), "{what} was printed: {shown}");
        }
        assert!(
            shown.contains("401") && shown.contains("denied"),
            "the rest of the answer survives: {shown}"
        );
    }

    #[test]
    fn import_posts_the_file_field_with_its_bytes_untouched() {
        let (url, server) = serve_once("200 OK", "success");
        // CRLF inside a CDATA must arrive as CRLF: the Importer stores a script verbatim.
        let payload = b"<Entities><Things><Thing name=\"T\"><code><![CDATA[a();\r\nb();]]></code></Thing></Things></Entities>";
        client_for(url).import_entity("T.xml", payload).unwrap();
        let request = server.join().unwrap();

        let text = String::from_utf8_lossy(&request).into_owned();
        let head_end = text.find("\r\n\r\n").unwrap();
        let (head, body) = (&text[..head_end], &request[head_end + 4..]);
        assert!(head.starts_with(&format!("POST /Thingworx/Importer?{IMPORT_QUERY} HTTP/1.1")));
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains("authorization: basic dxnlcjpwyxnz"));
        assert!(lower.contains("x-xsrf-token: twx-xsrf-token-value"));
        let boundary = lower
            .lines()
            .find_map(|line| line.strip_prefix("content-type: multipart/form-data; boundary="))
            .expect("a multipart content type")
            .to_string();

        // Built by hand, not with `multipart`, so a framing bug cannot hide on both sides.
        let mut expected = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"T.xml\"\r\n\
             Content-Type: text/xml\r\n\r\n"
        )
        .into_bytes();
        expected.extend_from_slice(payload);
        expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        assert_eq!(
            body,
            expected.as_slice(),
            "the body is exactly one framed file field"
        );
        let body_text = String::from_utf8_lossy(body);
        assert!(body_text.contains("name=\"file\"; filename=\"T.xml\""));
        assert!(body.windows(payload.len()).any(|window| window == payload));
    }

    #[test]
    fn check_script_redacts_a_secret_the_message_echoes() {
        let reply = r#"{"rows":[{"status":false,"lineNumber":1,"columnNumber":1,"message":"bad token near hunter2-secret"}]}"#;
        let (url, server) = serve_once("200 OK", reply);
        let mut client = client_for(url);
        client.secrets = vec!["hunter2-secret".into()];
        let checked = client.check_script("var x = ;\n").unwrap();
        server.join().unwrap();
        assert_eq!(checked.message, "bad token near <redacted>");
    }

    #[test]
    fn check_script_posts_the_typed_request_and_reads_the_one_row_response() {
        let reply =
            r#"{"rows":[{"status":false,"lineNumber":7,"columnNumber":11,"message":"bad token"}]}"#;
        let (url, server) = serve_once("200 OK", reply);
        let checked = client_for(url).check_script("var x = ;\n").unwrap();
        assert_eq!(
            checked,
            ScriptCheck {
                status: false,
                line_number: 7,
                column_number: 11,
                message: "bad token".to_string(),
            }
        );

        let request = server.join().unwrap();
        let split = request
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap()
            + 4;
        let head = String::from_utf8_lossy(&request[..split]).to_ascii_lowercase();
        assert!(head.starts_with(
            "post /thingworx/resources/scriptservices/services/checkscriptwithlinesandcolumns http/1.1"
        ));
        assert!(head.contains("content-type: application/json"));
        assert!(head.contains("authorization: basic dxnlcjpwyxnz"));
        assert_eq!(&request[split..], br#"{"script":"var x = ;\n"}"#);
    }

    #[test]
    fn rest_delete_matches_composers_exact_request_shape() {
        let (url, server) = serve_once("200 OK", "");
        client_for(url)
            .delete_entity_rest(&EntityKey::new("DataShapes", "A B shape").unwrap())
            .unwrap();
        let request = server.join().unwrap();
        let end = request
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap()
            + 4;
        let head = String::from_utf8_lossy(&request[..end]);
        assert!(head.starts_with(
            "DELETE /Thingworx/DataShapes/A%20B%20shape?Accept=application%2Fjson&Content-Type=application%2Fjson HTTP/1.1\r\n"
        ));
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains("authorization: basic dxnlcjpwyxnz\r\n"));
        assert!(lower.contains("accept: application/json\r\n"));
        assert!(lower.contains("content-type: application/json\r\n"));
        assert!(lower.contains("x-requested-with: xmlhttprequest\r\n"));
        assert_eq!(&request[end..], b"");
    }

    #[test]
    fn a_2xx_that_does_not_say_success_is_a_failure() {
        let (url, server) = serve_once("200 OK", "Import failed: nothing imported");
        let error = client_for(url)
            .import_entity("T.xml", b"<Entities/>")
            .unwrap_err();
        server.join().unwrap();
        assert!(matches!(error, ServerError::Rejected { .. }), "{error}");
    }

    #[test]
    fn an_import_the_server_refuses_carries_its_status() {
        let (url, server) = serve_once("406 Not Acceptable", "Not Acceptable");
        let error = client_for(url)
            .import_entity("T.xml", b"<Entities/>")
            .unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(
                error,
                ServerError::Http {
                    method: Method::Post,
                    status: 406,
                    ..
                }
            ),
            "{error}"
        );
    }

    #[test]
    fn the_multipart_body_matches_the_wire_format_byte_for_byte() {
        let golden: &[u8] = b"--B\r\n\
Content-Disposition: form-data; name=\"file\"; filename=\"T.xml\"\r\n\
Content-Type: text/xml\r\n\
\r\n\
<x>\r\n</x>\r\n\
--B--\r\n";
        assert_eq!(multipart("B", "T.xml", b"<x>\r\n</x>"), golden);
    }

    #[test]
    fn the_boundary_never_occurs_in_the_payload() {
        let first = boundary_from(7, b"");
        // A payload that contains the boundary that would otherwise be chosen.
        let hostile = format!("x{first}y");
        let chosen = boundary_from(7, hostile.as_bytes());
        assert_ne!(chosen, first);
        assert!(!hostile.contains(&chosen));
    }

    #[test]
    fn a_call_target_cannot_climb_out_of_its_collection() {
        // Refused before any request: the URL points nowhere a request could reach.
        for bad in [
            "",
            "Things/",
            "/X",
            "Things/../Users",
            "..",
            "Things/X/Y",
            "Things/.",
        ] {
            let error: ServerError = super::super::entity::key::ServiceTarget::parse(bad)
                .unwrap_err()
                .into();
            assert!(
                matches!(error, ServerError::InvalidUrl(_)),
                "{bad:?}: {error}"
            );
        }
    }

    #[test]
    fn service_calls_keep_their_existing_urls_for_typed_targets() {
        for (target, expected) in [
            (
                super::super::entity::key::ServiceTarget::parse("A Thing").unwrap(),
                "/Thingworx/Things/A%20Thing/Services/S%20name",
            ),
            (
                super::super::entity::key::ServiceTarget::entity("Widgets", "%#?é").unwrap(),
                "/Thingworx/Widgets/%25%23%3F%C3%A9/Services/S%20name",
            ),
            (
                super::super::entity::key::ServiceTarget::platform(
                    "Resources",
                    "SourceControlFunctions",
                ),
                "/Thingworx/Resources/SourceControlFunctions/Services/S%20name",
            ),
        ] {
            let (url, server) = serve_once("200 OK", "");
            client_for(url)
                .call_service(
                    &target,
                    "S name",
                    &serde_json::json!({}),
                    Duration::from_secs(1),
                )
                .unwrap();
            let request = server.join().unwrap();
            let line = String::from_utf8_lossy(&request)
                .lines()
                .next()
                .unwrap()
                .to_string();
            assert!(
                line.starts_with(&format!("POST {expected} HTTP/1.1")),
                "{line}"
            );
        }
    }

    #[test]
    fn a_service_body_is_sized_exactly_so_it_never_moves_while_written() {
        let parameters = serde_json::json!({ "data": "db-secret", "rows": [1, "é", null] });
        let mut sizer = ByteCount(0);
        serde_json::to_writer(&mut sizer, &parameters).unwrap();
        let mut body = Vec::with_capacity(sizer.0);
        let start = body.as_ptr();
        serde_json::to_writer(&mut body, &parameters).unwrap();
        assert_eq!(body.len(), sizer.0);
        assert_eq!(
            body.as_ptr(),
            start,
            "a reallocation would leave a copy behind"
        );
        assert_eq!(body, serde_json::to_vec(&parameters).unwrap());
    }

    #[test]
    fn a_filename_cannot_break_out_of_its_header() {
        let body = multipart("b", "evil\"\r\nX: y.xml", b"p");
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("filename=\"evil___X: y.xml\""));
        assert_eq!(text.matches("\r\n").count(), 6);
    }

    /// A proxy or an old servlet answers an error in Latin-1. The status still decides: a 404
    /// stays a 404, so "does it exist" and the Importer's 406 handling keep working.
    #[test]
    fn an_error_status_with_a_non_utf8_body_is_still_http() {
        let key = EntityKey::new("Things", "Acme.Gone").unwrap();
        let (url, server) = serve_raw(
            "404 Not Found",
            "text/plain; charset=ISO-8859-1",
            b"Entit\xe9 introuvable",
        );
        let error = client_for(url).fetch_entity_json(&key).unwrap_err();
        server.join().unwrap();
        assert!(error.is_not_found(), "{error}");
        assert!(error.to_string().contains("HTTP 404"), "{error}");

        let (url, server) = serve_raw("401 Unauthorized", "text/plain", b"refus\xe9");
        let error = client_for(url).fetch_entity_json(&key).unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(error, ServerError::Http { status: 401, .. }),
            "{error}"
        );
    }

    /// The message names the method the client sent, so a failed read does not read as a failed
    /// write.
    #[test]
    fn an_invalid_response_names_the_method_that_was_sent() {
        let (url, server) = serve_once("200 OK", "not json");
        let error = client_for(url).list_entity_rows("Things").unwrap_err();
        server.join().unwrap();
        assert!(
            error.to_string().starts_with("GET http://127.0.0.1:"),
            "{error}"
        );
        assert!(error.to_string().contains("invalid response"), "{error}");

        let (url, server) = serve_once("200 OK", "not json");
        let error = client_for(url).check_script("var a;").unwrap_err();
        server.join().unwrap();
        assert!(error.to_string().starts_with("POST "), "{error}");

        let (url, server) = serve_once("200 OK", "Import failed: nothing imported");
        let error = client_for(url)
            .import_entity("T.xml", b"<Entities/>")
            .unwrap_err();
        server.join().unwrap();
        assert!(error.to_string().starts_with("POST "), "{error}");
    }

    /// Every call carries the sign-in, XSRF and XMLHttpRequest headers. A call leaves out one
    /// header only where it is wrong: a file download sends no `Accept`.
    #[test]
    fn every_request_carries_the_standard_headers() {
        let header_names = |request: &[u8]| -> Vec<String> {
            String::from_utf8_lossy(request)
                .lines()
                .skip(1)
                .take_while(|line| !line.is_empty())
                .filter_map(|line| line.split_once(':'))
                .map(|(name, value)| format!("{}:{}", name.to_ascii_lowercase(), value.trim()))
                .collect()
        };
        let standard = [
            "authorization",
            "content-type",
            "x-xsrf-token",
            "x-requested-with",
        ];
        let key = EntityKey::new("Things", "Acme.T").unwrap();

        let (url, server) = serve_once("200 OK", r#"{"rows":[]}"#);
        client_for(url).list_entity_rows("Things").unwrap();
        let names = header_names(&server.join().unwrap());
        for name in standard.iter().chain(&["accept"]) {
            assert!(
                names.iter().any(|n| n.split(':').next() == Some(name)),
                "GET lacks {name}: {names:?}"
            );
        }

        let (url, server) = serve_once("200 OK", "");
        client_for(url).delete_entity_rest(&key).unwrap();
        let names = header_names(&server.join().unwrap());
        for name in standard.iter().chain(&["accept"]) {
            assert!(
                names.iter().any(|n| n.split(':').next() == Some(name)),
                "DELETE lacks {name}: {names:?}"
            );
        }

        let (url, server) = serve_once("200 OK", "bytes");
        client_for(url)
            .download_file("Acme.Repo", "a/b.png")
            .unwrap();
        let names = header_names(&server.join().unwrap());
        for name in standard {
            assert!(
                names.iter().any(|n| n.split(':').next() == Some(name)),
                "download lacks {name}: {names:?}"
            );
        }
        // The HTTP client adds `*/*` itself; the point is that twaco names no media type.
        assert!(
            !names.iter().any(|n| n.starts_with("accept:application")),
            "{names:?}"
        );
    }

    /// A UTF-16 error body holds the password with NUL bytes between its letters, so the scrub
    /// cannot see it. The body stays out of the error.
    #[test]
    fn an_error_body_in_another_charset_is_left_out_of_the_error() {
        // "pass" as UTF-16LE, which is the client_for password.
        let (url, server) = serve_raw(
            "401 Unauthorized",
            "text/plain; charset=utf-16le",
            b"p\0a\0s\0s\0 \0b\0a\0d\0",
        );
        let error = client_for(url)
            .fetch_entity_json(&EntityKey::new("Things", "Acme.T").unwrap())
            .unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(error, ServerError::Http { status: 401, .. }),
            "{error}"
        );
        let text = format!("{error} {error:?}");
        assert!(!text.contains('\0') && !text.contains("p\0a"), "{text:?}");
        assert!(
            text.contains("utf-16le") && text.contains("16 bytes"),
            "{text}"
        );
    }

    /// An unlabelled UTF-16 error body holds the password with NUL bytes between its letters. The
    /// scrub cannot see it, so the body stays out of the error.
    #[test]
    fn an_unlabelled_utf16_error_body_never_shows_the_password() {
        let body = b"b\0a\0d\0 \0p\0a\0s\0s\0";
        let (url, server) = serve_raw("401 Unauthorized", "text/plain", body);
        let error = client_for(url)
            .fetch_entity_json(&EntityKey::new("Things", "Acme.T").unwrap())
            .unwrap_err();
        server.join().unwrap();
        let text = format!("{error} {error:?}");
        assert!(!text.contains('\0') && !text.contains("p\0a"), "{text:?}");
        // `client_for` registers "pass" as the profile password: no form of it may appear.
        assert!(!text.contains("pass"), "{text:?}");
        assert!(
            text.contains("body not shown") && text.contains("16 bytes"),
            "{text}"
        );
    }

    /// A download calls `checked_bytes` directly, so it needs the same guard.
    #[test]
    fn a_download_error_body_in_utf16_never_shows_the_password() {
        let body = b"p\0a\0s\0s\0";
        let (url, server) = serve_raw("500 Error", "text/plain", body);
        let error = client_for(url)
            .download_file("Acme.Repo", "a/b.png")
            .unwrap_err();
        server.join().unwrap();
        let text = format!("{error} {error:?}");
        assert!(!text.contains('\0') && !text.contains("p\0a"), "{text:?}");
        assert!(text.contains("body not shown"), "{text}");
    }

    /// A repository listing with no `rows` is an error. No body at all is an empty listing.
    #[test]
    fn a_repository_listing_without_rows_is_an_error_and_an_empty_reply_is_empty() {
        use crate::core::repo::Remote;
        let (url, server) = serve_once("200 OK", "{}");
        let error = client_for(url).repositories().unwrap_err();
        server.join().unwrap();
        assert!(
            matches!(error, ServerError::InvalidResponse { .. })
                && error.to_string().contains("no rows"),
            "{error}"
        );
        let (url, server) = serve_once("200 OK", "");
        assert_eq!(
            client_for(url).repositories().unwrap(),
            Vec::<String>::new()
        );
        server.join().unwrap();
        let (url, server) = serve_once("200 OK", r#"{"rows":[{"name":"B"},{"name":"A"}]}"#);
        assert_eq!(client_for(url).repositories().unwrap(), ["A", "B"]);
        server.join().unwrap();
    }

    /// An unlabelled Latin-1 error body is not UTF-8, so it is left out with its byte count.
    #[test]
    fn an_unlabelled_latin1_error_body_is_left_out_with_its_byte_count() {
        let (url, server) = serve_raw("500 Error", "text/plain", b"caf\xE9 failed");
        let error = client_for(url)
            .fetch_entity_json(&EntityKey::new("Things", "Acme.T").unwrap())
            .unwrap_err();
        server.join().unwrap();
        let text = error.to_string();
        assert!(
            text.contains("body not shown: not UTF-8 text, 11 bytes"),
            "{text}"
        );
        assert!(!text.contains("caf"), "{text}");
    }
}
