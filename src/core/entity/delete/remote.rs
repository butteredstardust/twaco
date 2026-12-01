use crate::core::backup;
use crate::core::config::Solution;
use crate::core::entity::key::{EntityKey, ServiceTarget};
use crate::core::server::{Client, ServerError};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

pub trait Remote {
    /// Persisted IndustrialThing gateway references, which incoming dependencies omit.
    fn industrial_references(&self) -> Result<Vec<(String, String)>, ServerError>;
    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError>;
    fn incoming(&self, key: &EntityKey) -> Result<Vec<Dependent>, ServerError>;
    fn fetch(&self, key: &EntityKey) -> Result<Vec<u8>, ServerError>;
    /// The entity's Exporter XML, which imports back as it is; `None` when the server lacks it.
    fn export(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError>;
    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError>;
    fn delete_service(&self, service: &str, name: &str) -> Result<(), ServerError>;
    fn delete_rest(&self, key: &EntityKey) -> Result<(), ServerError>;
    /// Save the server's export of each entity before it is deleted; the set's folder, relative to
    /// the solution, or `None` when none of them exists.
    fn backup(
        &self,
        solution: &Solution,
        entities: &[EntityKey],
        stamp: &str,
    ) -> Result<Option<String>, backup::BackupError>;
}

impl Remote for Client {
    fn industrial_references(&self) -> Result<Vec<(String, String)>, ServerError> {
        let target = ServiceTarget::platform("ThingShapes", "IndustrialThingShape");
        let service = "QueryImplementingThingsWithData";
        let invalid = || ServerError::InvalidResponse {
            method: crate::core::server::Method::Post,
            url: format!("{target}/Services/{service}"),
            why: "expected rows with name and IndustrialThing gateway reference".into(),
        };
        let value = self
            .call_service(
                &target,
                service,
                &serde_json::json!({"maxItems": i32::MAX}),
                Duration::from_secs(120),
            )?
            .ok_or_else(invalid)?;
        let rows = value["rows"].as_array().ok_or_else(invalid)?;
        rows.iter()
            .map(|row| {
                let name = row["name"].as_str().ok_or_else(invalid)?;
                let gateway = match &row["IndustrialThing"] {
                    Value::Null => "",
                    Value::String(value) => value,
                    _ => return Err(invalid()),
                };
                Ok((name.to_string(), gateway.to_string()))
            })
            .collect()
    }

    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
        self.entity_exists(key)
    }

    fn incoming(&self, key: &EntityKey) -> Result<Vec<Dependent>, ServerError> {
        incoming_dependencies(self, key)
    }

    fn fetch(&self, key: &EntityKey) -> Result<Vec<u8>, ServerError> {
        self.fetch_entity(key)
    }

    fn export(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        backup::Remote::export(self, key)
    }

    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError> {
        self.import_entity(file_name, xml)
    }

    fn delete_service(&self, service: &str, name: &str) -> Result<(), ServerError> {
        self.call_service(
            &ServiceTarget::platform("Resources", "EntityServices"),
            service,
            &serde_json::json!({ "name": name }),
            Duration::from_secs(120),
        )?;
        Ok(())
    }

    fn delete_rest(&self, key: &EntityKey) -> Result<(), ServerError> {
        self.delete_entity_rest(key)
    }

    fn backup(
        &self,
        solution: &Solution,
        entities: &[EntityKey],
        stamp: &str,
    ) -> Result<Option<String>, backup::BackupError> {
        let set = backup::save(self, solution, "entity delete", entities, stamp)?;
        Ok(set.map(|set| solution.relative(&set.dir)))
    }
}

/// The entities the server records as depending on `key`: `GetIncomingDependencies`, which sees
/// structural references only (see `DEPENDENCY_LIMIT`).
pub(crate) fn incoming_dependencies(
    client: &Client,
    key: &EntityKey,
) -> Result<Vec<Dependent>, ServerError> {
    let target = ServiceTarget::Entity(key.clone());
    let value = client
        .call_service(
            &target,
            "GetIncomingDependencies",
            &serde_json::json!({}),
            Duration::from_secs(120),
        )?
        // An empty reply is not "no dependents": the guard would pass on a reply that says nothing.
        .ok_or_else(|| ServerError::InvalidResponse {
            method: crate::core::server::Method::Post,
            url: format!("{target}/Services/GetIncomingDependencies"),
            why: "the reply is empty; expected an InfoTable with rows".to_string(),
        })?;
    let rows = value.get("rows").and_then(Value::as_array).ok_or_else(|| {
        ServerError::InvalidResponse {
            method: crate::core::server::Method::Post,
            url: format!("{target}/Services/GetIncomingDependencies"),
            why: "expected an InfoTable with rows".to_string(),
        }
    })?;
    rows.iter()
        .map(|row| {
            let name = row.get("name").and_then(Value::as_str).ok_or_else(|| {
                ServerError::InvalidResponse {
                    method: crate::core::server::Method::Post,
                    url: format!("{target}/Services/GetIncomingDependencies"),
                    why: "a row has no string name".to_string(),
                }
            })?;
            let entity_type = row.get("type").and_then(Value::as_str).ok_or_else(|| {
                ServerError::InvalidResponse {
                    method: crate::core::server::Method::Post,
                    url: format!("{target}/Services/GetIncomingDependencies"),
                    why: "a row has no string type".to_string(),
                }
            })?;
            Ok(Dependent {
                collection: dependency_collection(entity_type),
                name: name.to_string(),
            })
        })
        .collect()
}

/// A Thing's dependency services run only while it is enabled; a disabled Thing answers
/// `HTTP 503: Thing [...] is not enabled`, so its dependents are unknown rather than none.
pub(crate) fn is_disabled_thing(key: &EntityKey, error: &ServerError) -> bool {
    key.collection() == "Things"
        && matches!(error, ServerError::Http { status: 503, body, .. } if body.contains("is not enabled"))
}

fn dependency_collection(entity_type: &str) -> String {
    match entity_type {
        "DataShape" => "DataShapes",
        "ThingShape" => "ThingShapes",
        "ThingTemplate" => "ThingTemplates",
        "MediaEntity" => "MediaEntities",
        "StateDefinition" => "StateDefinitions",
        "StyleDefinition" => "StyleDefinitions",
        "StyleTheme" => "StyleThemes",
        other if other.ends_with('s') => other,
        other => return format!("{other}s"),
    }
    .to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Dependent {
    pub collection: String,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::profile::Profile;
    use std::io::{Read, Write};

    /// Answer one request with `200` and `reply`.
    fn serve(reply: &'static str) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 8192];
            let mut request = Vec::new();
            let header_end = loop {
                let read = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..read]);
                if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                assert!(read > 0, "connection closed before the headers ended");
            };
            // Read the whole body before the reply. A close with unread bytes resets the
            // connection, and the client then fails with a transport error.
            let head = String::from_utf8_lossy(&request[..header_end]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map_or(0, |value| value.trim().parse::<usize>().unwrap());
            while request.len() < header_end + length {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "connection closed before the body ended");
                request.extend_from_slice(&buffer[..read]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        });
        (format!("http://{address}/Thingworx/"), handle)
    }

    fn incoming(reply: &'static str) -> Result<Vec<Dependent>, ServerError> {
        let (url, server) = serve(reply);
        let client = Client::new(Profile {
            url,
            username: "u".into(),
            password: "pw-secret-1".into(),
            app_key: None,
            sdk: None,
            extra: Default::default(),
        });
        let result = incoming_dependencies(&client, &EntityKey::new("Things", "Acme.T").unwrap());
        server.join().unwrap();
        result
    }

    #[test]
    fn a_blank_dependency_reply_is_refused_not_read_as_no_dependents() {
        for reply in ["", "  \n"] {
            let error = incoming(reply).unwrap_err();
            assert!(error.to_string().contains("empty"), "{error}");
        }
    }

    #[test]
    fn an_empty_row_list_means_no_dependents() {
        assert_eq!(incoming(r#"{"rows":[]}"#).unwrap(), Vec::new());
    }
}
