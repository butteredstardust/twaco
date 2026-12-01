//! Writing service sidecars back into an entity document.
//!
//! Only the definition blocks and script payloads move; every other byte is copied through by
//! the splice engine.
//!
//! Script layout is not content. Extraction dedents, drops blank lines at the edges, and joins
//! several CDATA nodes, but sync leaves the raw payload untouched when that extracted script
//! equals the sidecar. An edited script is written in the configured layout; `--relayout` makes
//! that rewrite explicit without a content edit. Either kind of write settles after one pass.

use super::relocate;
use super::scan::{self, Kind, Token};
use super::sidecar::{self, ServiceSidecar, ServiceSidecarKind, SidecarError};
use super::splice::{self, Edit};
use std::collections::{BTreeMap, BTreeSet};

/// What a sync would do, or did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Services whose definition or script the sidecars change.
    pub changed: Vec<String>,
    /// Services already matching their sidecars.
    pub unchanged: Vec<String>,
    /// In the entity, with no sidecar to write back. Removing a service needs saying so.
    pub(crate) only_in_entity: Vec<String>,
    /// A sidecar the entity has no writable service for. Adding one needs saying so.
    pub(crate) only_in_sidecars: Vec<String>,
    /// Run-time permission resources removed with the services they named.
    pub(crate) dropped_permissions: Vec<String>,
    /// Overrides of inherited services with no sidecar yet: left as they are, never removed (a
    /// repository extracted before overrides had sidecars has none; `extract` writes them, and
    /// `thing service override --revert` removes an override).
    pub(crate) unextracted_overrides: Vec<String>,
}

impl SyncReport {
    /// Whether anything would be added or removed rather than updated in place.
    pub(crate) fn has_structural_change(&self) -> bool {
        !self.only_in_entity.is_empty() || !self.only_in_sidecars.is_empty()
    }
}

/// Write sidecars back into an entity document.
///
/// A sidecar with no service, or a script service with no sidecar, is refused unless
/// `allow_structural_change` says the add or remove is meant: a sidecar that has quietly
/// disappeared should not silently delete a service, and a stray one should not silently add
/// one. When it is meant, the service is added (its definition from the sidecar, its Script
/// implementation shaped like one already in the entity) or removed, definition and
/// implementation both.
///
/// `indent_cdata_payload` governs edited scripts. `relayout` applies it to unchanged scripts too.
pub fn sync(
    src: &[u8],
    sidecars: &BTreeMap<String, ServiceSidecar>,
    allow_structural_change: bool,
    indent_cdata_payload: bool,
    relayout: bool,
) -> Result<(Vec<u8>, SyncReport), SidecarError> {
    sync_with_overrides(
        src,
        sidecars,
        allow_structural_change,
        indent_cdata_payload,
        relayout,
        false,
        &BTreeSet::new(),
    )
}

/// Add one already-validated inherited-service override through the usual implementation writer.
pub(crate) fn add_override(
    src: &[u8],
    sidecars: &BTreeMap<String, ServiceSidecar>,
    indent_cdata_payload: bool,
) -> Result<(Vec<u8>, SyncReport), SidecarError> {
    sync_with_overrides(
        src,
        sidecars,
        true,
        indent_cdata_payload,
        false,
        true,
        &BTreeSet::new(),
    )
}

/// Remove only named inherited implementations. Ordinary sync deliberately leaves missing
/// override sidecars alone, because a repository upgraded before script-only sidecars existed
/// must not lose them.
pub(crate) fn remove_overrides(
    src: &[u8],
    sidecars: &BTreeMap<String, ServiceSidecar>,
    names: &BTreeSet<String>,
    indent_cdata_payload: bool,
) -> Result<(Vec<u8>, SyncReport), SidecarError> {
    sync_with_overrides(
        src,
        sidecars,
        true,
        indent_cdata_payload,
        false,
        false,
        names,
    )
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn sync_with_overrides(
    src: &[u8],
    sidecars: &BTreeMap<String, ServiceSidecar>,
    allow_structural_change: bool,
    indent_cdata_payload: bool,
    relayout: bool,
    allow_override_add: bool,
    removed_overrides: &BTreeSet<String>,
) -> Result<(Vec<u8>, SyncReport), SidecarError> {
    let tokens = scan::tokenize(src)?;
    let host = sidecar::member_host_of(&tokens, src).ok_or(SidecarError::NotAnEntity)?;
    let definitions = sidecar::named_children_of(
        &tokens,
        src,
        host,
        "ServiceDefinitions",
        "ServiceDefinition",
    )?;
    let implementations = sidecar::named_children_of(
        &tokens,
        src,
        host,
        "ServiceImplementations",
        "ServiceImplementation",
    )?;

    let mut report = SyncReport::default();
    let mut edits: Vec<Edit> = Vec::new();
    // Tracked rather than inferred from implementation names: a sidecar naming an SQL service is
    // not writable, and reporting it as handled would lose the intended edit.
    let mut consumed: BTreeSet<&str> = BTreeSet::new();

    for (name, &implementation) in &implementations {
        if sidecar::handler_of(&tokens, src, implementation)? != "Script" {
            continue;
        }
        let Some(sidecar) = sidecars.get(name) else {
            // A defined service with no folder is a removal; an override only when named.
            if definitions.contains_key(name) || removed_overrides.contains(name) {
                report.only_in_entity.push(name.clone());
            } else {
                report.unextracted_overrides.push(name.clone());
            }
            continue;
        };
        consumed.insert(name.as_str());

        let definition = definitions.get(name).copied();
        match (definition.is_some(), &sidecar.kind) {
            (true, ServiceSidecarKind::Override { .. }) => {
                return Err(SidecarError::WrongKind {
                    name: name.clone(),
                    why: "the entity has a local ServiceDefinition, so add definition.xml to this service folder".to_string(),
                });
            }
            (false, ServiceSidecarKind::Defined { .. }) => {
                return Err(SidecarError::WrongKind {
                    name: name.clone(),
                    why: "the entity only overrides an inherited service, so remove definition.xml from this service folder".to_string(),
                });
            }
            _ => {}
        }

        let mut touched = false;

        if let (Some(definition), Some(wanted)) = (definition, sidecar.definition()) {
            // The definition block. The sidecar holds it trimmed and LF-normalised, and the span
            // starts after the line's own indentation, so writing the trimmed text back is
            // position-exact. The line ending comes from the block being replaced rather than from
            // the document, so a stray CRLF in one block cannot reclassify the whole file and turn
            // the next sync's output into `\r\r\n`.
            let block = scan::element_span(&tokens, definition).ok_or(SidecarError::Unnamed {
                what: "ServiceDefinition",
                at: tokens[definition].span.start,
            })?;
            let existing_block = String::from_utf8_lossy(block.of(src)).into_owned();
            let wanted = wanted.trim_end_matches(['\n', '\r']).replace("\r\n", "\n");
            let rendered = match newline_of(&existing_block) {
                "\r\n" => wanted.replace('\n', "\r\n"),
                _ => wanted,
            };
            if rendered != existing_block {
                edits.push(Edit::new(block, rendered.into_bytes()));
                touched = true;
            }
        }

        // Layout is not content. Preserve an unchanged script's payload byte for byte, even
        // when its shape disagrees with the configured layout. `--relayout` is the explicit
        // migration path and deliberately skips this guard. The comparison reuses extraction's
        // own reader so sync cannot grow a subtly different de-indenter.
        let existing_script = sidecar::script_of(&tokens, src, implementation, name)?;
        // A payload whose line endings are mixed is rewritten even when its text is the
        // sidecar's: the comparison folds line endings, so nothing else would ever repair it.
        let mixed = script_region(&tokens, src, implementation)
            .is_some_and(|(_, existing)| mixed_line_endings(&existing));
        if relayout || mixed || existing_script != sidecar.script() {
            // The whole CDATA region is rebuilt rather than its payload patched, so a script
            // containing `]]>` is split across sections instead of closing the first one early,
            // and a `<code>` holding text or nothing at all can still receive a script.
            if let Some(open) = empty_code_span(&tokens, src, implementation) {
                // Write nothing for an empty sidecar: the empty element already means that.
                if !sidecar.script().is_empty() {
                    let payload = render_payload(
                        "",
                        sidecar.script(),
                        newline_of(&String::from_utf8_lossy(src)),
                        indent_cdata_payload,
                    );
                    let mut replacement = b">".to_vec();
                    replacement.extend_from_slice(&scan::render_cdata(payload.as_bytes()));
                    replacement.extend_from_slice(b"</code>");
                    edits.push(Edit::new(open, replacement));
                    touched = true;
                }
            } else if let Some((region, existing)) = script_region(&tokens, src, implementation) {
                let in_cdata = region.of(src).starts_with(b"<![CDATA[");
                if !scan::only_cdata_and_text(&tokens, src, region, in_cdata) {
                    return Err(SidecarError::MarkupInScript { name: name.clone() });
                }
                let payload = render_payload(
                    &existing,
                    sidecar.script(),
                    newline_of(&existing),
                    indent_cdata_payload,
                );
                let replacement = scan::render_cdata(payload.as_bytes());
                if replacement != region.of(src) {
                    edits.push(Edit::new(region, replacement));
                    touched = true;
                }
            }
        }

        if touched {
            report.changed.push(name.clone());
        } else {
            report.unchanged.push(name.clone());
        }
    }

    for name in sidecars.keys() {
        if !consumed.contains(name.as_str()) {
            report.only_in_sidecars.push(name.clone());
        }
    }

    if report.has_structural_change() {
        if !allow_structural_change {
            return Err(SidecarError::StructuralChange {
                added: report.only_in_sidecars.clone(),
                removed: report.only_in_entity.clone(),
            });
        }
        let (structural, dropped) = structural_edits(
            &tokens,
            src,
            host,
            &definitions,
            &implementations,
            sidecars,
            &report,
            indent_cdata_payload,
            allow_override_add,
        )?;
        edits.extend(structural);
        report.dropped_permissions = dropped;
    }

    let out = splice::splice(src, &edits).map_err(SidecarError::Splice)?;
    Ok((out, report))
}

/// The edits that add the services only the sidecars have and remove the script services only
/// the entity has. Every added service goes into each section as one insertion, since two
/// insertions at one point would be ambiguous.
#[allow(clippy::too_many_arguments)]
fn structural_edits(
    tokens: &[Token],
    src: &[u8],
    host: usize,
    definitions: &BTreeMap<String, usize>,
    implementations: &BTreeMap<String, usize>,
    sidecars: &BTreeMap<String, ServiceSidecar>,
    report: &SyncReport,
    indent_cdata_payload: bool,
    allow_override_add: bool,
) -> Result<(Vec<Edit>, Vec<String>), SidecarError> {
    let mut edits = Vec::new();
    let definitions_at = scan::child_tags(tokens, src, "ServiceDefinitions", host)
        .first()
        .copied();
    let implementations_at = scan::child_tags(tokens, src, "ServiceImplementations", host)
        .first()
        .copied();

    for name in &report.only_in_entity {
        let mut members = vec![(implementations_at, implementations[name])];
        if let Some(&definition) = definitions.get(name) {
            members.push((definitions_at, definition));
        }
        for (section, element) in members {
            let section = section.ok_or(SidecarError::Scan(scan::ScanError::Malformed {
                what: "service section",
                at: tokens[element].span.start,
            }))?;
            let block = relocate::block_of(tokens, src, section, element)?;
            edits.push(Edit::new(block.span, Vec::new()));
        }
    }
    // A run-time permission for a removed service grants on nothing; it goes with the service,
    // unless a property or event of the same name is what it names.
    let mut dropped = Vec::new();
    if !report.only_in_entity.is_empty() {
        let mut other_members = BTreeSet::new();
        for (section, member) in [
            ("PropertyDefinitions", "PropertyDefinition"),
            ("EventDefinitions", "EventDefinition"),
        ] {
            other_members.extend(
                sidecar::named_children_of(tokens, src, host, section, member)?.into_keys(),
            );
        }
        // The entity's own block, a direct child of the entity element, never one nested deeper.
        let entity = sidecar::entity_element(tokens, src).or_else(|| {
            tokens
                .iter()
                .position(|token| matches!(token.kind, Kind::Start))
        });
        let run_time = entity.into_iter().flat_map(|entity| {
            scan::child_tags(tokens, src, "RunTimePermissions", entity)
                .into_iter()
                .filter(|&at| matches!(tokens[at].kind, Kind::Start))
        });
        for run_time in run_time {
            for permissions in scan::child_tags(tokens, src, "Permissions", run_time) {
                let resource = scan::attribute(src, &tokens[permissions], "resourceName")?
                    .map(|span| scan::decode_entities(&String::from_utf8_lossy(span.of(src))));
                let Some(resource) = resource else { continue };
                if report.only_in_entity.contains(&resource)
                    && definitions.contains_key(&resource)
                    && !other_members.contains(&resource)
                {
                    let block = relocate::block_of(tokens, src, run_time, permissions)?;
                    edits.push(Edit::new(block.span, Vec::new()));
                    dropped.push(resource);
                }
            }
        }
    }

    if report.only_in_sidecars.is_empty() {
        return Ok((edits, dropped));
    }
    for name in &report.only_in_sidecars {
        let why = if sidecars[name].is_override() && !allow_override_add {
            Some("an override needs an existing inherited implementation; twaco cannot add one without its definition".to_string())
        } else if implementations.contains_key(name) && !definitions.contains_key(name) {
            Some("the entity implements it already, overriding an inherited service".to_string())
        } else if implementations.contains_key(name) {
            Some("the entity has it already, and it is not a script service".to_string())
        } else if definitions.contains_key(name) {
            Some("the entity defines it already, with no implementation of its own".to_string())
        } else if name.contains(['"', '<', '>', '&']) || name.trim().is_empty() {
            Some("the name is not a service name".to_string())
        } else if sidecars[name].is_override() {
            // An override's definition is its ancestor's, checked by the caller that adds it.
            None
        } else {
            match sidecars[name].definition().and_then(defined_name) {
                Some(defined) if defined == *name => None,
                Some(defined) => Some(format!(
                    "its definition.xml names the service {defined:?}; the folder and the \
                     definition's name must agree"
                )),
                None => Some(
                    "its definition.xml is not one <ServiceDefinition> with a name".to_string(),
                ),
            }
        };
        if let Some(why) = why {
            return Err(SidecarError::CannotAdd {
                name: name.clone(),
                why,
            });
        }
    }
    let cannot_add = |why: String| SidecarError::CannotAdd {
        name: report.only_in_sidecars.join(", "),
        why,
    };

    // The template every new implementation copies: a script service of this entity, so the
    // new one is laid out as the document already is.
    let template = implementations.values().copied().find(|&implementation| {
        matches!(
            sidecar::handler_of(tokens, src, implementation).as_deref(),
            Ok("Script")
        ) && script_region(tokens, src, implementation).is_some()
    });
    let template = match (template, implementations_at) {
        (Some(element), Some(section)) => {
            Some((element, relocate::block_of(tokens, src, section, element)?))
        }
        _ => None,
    };
    let own_lines = template.as_ref().map_or_else(
        || {
            definitions_at
                .or(implementations_at)
                .is_none_or(|at| relocate::starts_line(src, tokens[at].span.start))
        },
        |(_, block)| block.own_lines,
    );
    let newline = newline_of(&String::from_utf8_lossy(src));
    // The nesting unit: how far a section sits inside the element that holds it.
    let section_indent = definitions_at.or(implementations_at).map_or(0, |at| {
        relocate::indent_at(src, tokens[at].span.start).len()
    });
    let host_indent = relocate::indent_at(src, tokens[host].span.start).len();
    let unit = section_indent.saturating_sub(host_indent).max(1);

    // Definitions: an override only has an implementation, so it deliberately contributes no
    // block here.
    let defined_names: Vec<&String> = report
        .only_in_sidecars
        .iter()
        .filter(|name| sidecars[name.as_str()].definition().is_some())
        .collect();
    let definition_indent = definitions
        .values()
        .next()
        .map(|&at| relocate::indent_at(src, tokens[at].span.start).len())
        .unwrap_or(section_indent + unit);
    let mut definition_bytes = Vec::new();
    for name in &defined_names {
        let text = sidecars[name.as_str()]
            .definition()
            .expect("only Defined sidecars can be structurally added")
            .trim_end_matches(['\n', '\r'])
            .replace("\r\n", "\n")
            .replace('\n', newline);
        if own_lines {
            definition_bytes.extend(std::iter::repeat_n(b' ', definition_indent));
        }
        definition_bytes.extend_from_slice(text.as_bytes());
        if own_lines {
            definition_bytes.extend_from_slice(newline.as_bytes());
        }
    }
    let definition_block = relocate::Block {
        span: scan::Span::new(0, definition_bytes.len()),
        own_lines,
        indent: definition_indent,
        section_indent: definition_indent.saturating_sub(unit),
        cdata: Vec::new(),
    };
    let definition_edit = (!defined_names.is_empty())
        .then(|| {
            relocate::insert_edit(
                tokens,
                src,
                host,
                "ServiceDefinitions",
                &definition_block,
                &definition_bytes,
            )
            .map_err(cannot_add)
        })
        .transpose()?;

    // Implementations: the template renamed and holding the sidecar's script.
    let (indent, implementation_section_indent) = match &template {
        Some((_, block)) => (block.indent, block.section_indent),
        None => (section_indent + unit, section_indent),
    };
    let mut implementation_bytes = Vec::new();
    let mut cdata = Vec::new();
    for name in &report.only_in_sidecars {
        let script = sidecars[name].script();
        let (bytes, payload) = match &template {
            Some((element, block)) => templated_implementation(
                tokens,
                src,
                *element,
                block,
                name,
                script,
                indent_cdata_payload,
            )?,
            None => composed_implementation(
                name,
                script,
                own_lines,
                indent,
                unit,
                newline,
                indent_cdata_payload,
            ),
        };
        let offset = implementation_bytes.len();
        cdata.push(scan::Span::new(
            offset + payload.start,
            offset + payload.end,
        ));
        implementation_bytes.extend_from_slice(&bytes);
    }
    let implementation_block = relocate::Block {
        span: scan::Span::new(0, implementation_bytes.len()),
        own_lines,
        indent,
        section_indent: implementation_section_indent,
        cdata,
    };
    let implementation_edit = relocate::insert_edit(
        tokens,
        src,
        host,
        "ServiceImplementations",
        &implementation_block,
        &implementation_bytes,
    )
    .map_err(cannot_add)?;
    // Both sections missing put both new sections at one point: write them as one insertion,
    // definitions first, as Composer orders them.
    match definition_edit {
        Some(definition_edit)
            if definition_edit.span.is_empty()
                && definition_edit.span == implementation_edit.span =>
        {
            let mut both = definition_edit.replacement;
            both.extend_from_slice(&implementation_edit.replacement);
            edits.push(Edit::new(definition_edit.span, both));
        }
        Some(definition_edit) => {
            edits.push(definition_edit);
            edits.push(implementation_edit);
        }
        None => edits.push(implementation_edit),
    }
    Ok((edits, dropped))
}

/// The `name` of the one `ServiceDefinition` a definition sidecar holds.
fn defined_name(definition: &str) -> Option<String> {
    let tokens = scan::tokenize(definition.as_bytes()).ok()?;
    let mut elements = tokens
        .iter()
        .filter(|token| matches!(token.kind, Kind::Start | Kind::Empty));
    let first = elements.next()?;
    if first.name.of(definition.as_bytes()) != b"ServiceDefinition" {
        return None;
    }
    // Nothing but this one element: a second one would be inserted beside it unimplemented.
    let start = tokens
        .iter()
        .position(|token| std::ptr::eq(token, first))
        .expect("the token came from this list");
    let end = if matches!(first.kind, Kind::Empty) {
        start
    } else {
        scan::element_end(&tokens, start)?
    };
    if tokens[end + 1..]
        .iter()
        .any(|token| matches!(token.kind, Kind::Start | Kind::Empty))
    {
        return None;
    }
    scan::attribute(definition.as_bytes(), first, "name")
        .ok()
        .flatten()
        .map(|span| scan::decode_entities(&String::from_utf8_lossy(span.of(definition.as_bytes()))))
}

/// An existing script implementation's block, renamed and holding `script`, with where its
/// CDATA now sits within it.
fn templated_implementation(
    tokens: &[Token],
    src: &[u8],
    element: usize,
    block: &relocate::Block,
    name: &str,
    script: &str,
    indent_cdata_payload: bool,
) -> Result<(Vec<u8>, scan::Span), SidecarError> {
    let (region, existing) =
        script_region(tokens, src, element).ok_or_else(|| SidecarError::NoScript {
            name: name.to_string(),
        })?;
    let payload = render_payload(
        &existing,
        script,
        newline_of(&existing),
        indent_cdata_payload,
    );
    let replacement = scan::render_cdata(payload.as_bytes());
    let start = region.start - block.span.start;
    let end = region.end - block.span.start;
    // The script comes after the name attribute, so it is replaced first and the name's
    // position stays valid.
    let original = block.span.of(src);
    let mut bytes = original[..start].to_vec();
    bytes.extend_from_slice(&replacement);
    bytes.extend_from_slice(&original[end..]);
    let renamed =
        relocate::with_name(tokens, src, element, block, &bytes, name).map_err(|why| {
            SidecarError::CannotAdd {
                name: name.to_string(),
                why,
            }
        })?;
    // The name came before the script, so the script moved by the change in the name's length.
    let shifted = start + renamed.len() - bytes.len();
    Ok((
        renamed,
        scan::Span::new(shifted, shifted + replacement.len()),
    ))
}

/// A Script implementation written out the way Composer writes one, for an entity that has no
/// script service to copy the layout from.
fn composed_implementation(
    name: &str,
    script: &str,
    own_lines: bool,
    indent: usize,
    unit: usize,
    newline: &str,
    indent_cdata_payload: bool,
) -> (Vec<u8>, scan::Span) {
    let cdata =
        scan::render_cdata(render_payload("", script, newline, indent_cdata_payload).as_bytes());
    let open =
        format!("<ServiceImplementation description=\"\" handlerName=\"Script\" name=\"{name}\">");
    let lines: [(usize, &str); 16] = [
        (0, &open),
        (1, "<ConfigurationTables>"),
        (
            2,
            "<ConfigurationTable dataShapeName=\"\" description=\"\" isMultiRow=\"false\" name=\"Script\" ordinal=\"0\">",
        ),
        (3, "<DataShape>"),
        (4, "<FieldDefinitions>"),
        (
            5,
            "<FieldDefinition baseType=\"STRING\" description=\"code\" name=\"code\" ordinal=\"0\"></FieldDefinition>",
        ),
        (4, "</FieldDefinitions>"),
        (3, "</DataShape>"),
        (3, "<Rows>"),
        (4, "<Row>"),
        (5, "<code>\u{0}</code>"),
        (4, "</Row>"),
        (3, "</Rows>"),
        (2, "</ConfigurationTable>"),
        (1, "</ConfigurationTables>"),
        (0, "</ServiceImplementation>"),
    ];
    let mut bytes = Vec::new();
    let mut payload = scan::Span::new(0, 0);
    for (depth, line) in lines {
        if own_lines {
            bytes.extend(std::iter::repeat_n(b' ', indent + depth * unit));
        }
        match line.split_once('\u{0}') {
            Some((before, after)) => {
                bytes.extend_from_slice(before.as_bytes());
                payload = scan::Span::new(bytes.len(), bytes.len() + cdata.len());
                bytes.extend_from_slice(&cdata);
                bytes.extend_from_slice(after.as_bytes());
            }
            None => bytes.extend_from_slice(line.as_bytes()),
        }
        if own_lines {
            bytes.extend_from_slice(newline.as_bytes());
        }
    }
    (bytes, payload)
}

/// The closing `/>` of a self-closing `<code/>`, which a script write replaces with
/// `>` + CDATA + `</code>`. Only those two bytes change, so the rest of the file is untouched.
fn empty_code_span(tokens: &[Token], src: &[u8], implementation: usize) -> Option<scan::Span> {
    let code = sidecar::code_element_of(tokens, src, implementation)?;
    let span = tokens[code].span;
    (tokens[code].kind == Kind::Empty && span.of(src).ends_with(b"/>"))
        .then(|| scan::Span::new(span.end - 2, span.end))
}

/// The byte range a service's script occupies, and the text currently in it.
///
/// For a `<code>` holding CDATA this is the region spanning every CDATA node, so the whitespace
/// the document puts between `<code>` and `<![CDATA[` survives untouched. For a `<code>` holding
/// text or nothing it is the element's whole inner range, because there is no CDATA to preserve
/// the shape of.
fn script_region(
    tokens: &[Token],
    src: &[u8],
    implementation: usize,
) -> Option<(scan::Span, String)> {
    let code = sidecar::code_element_of(tokens, src, implementation)?;
    if tokens[code].kind == Kind::Empty {
        // `<code/>` has no inner range. `empty_code_span` handles it, so a caller that needs a
        // CDATA region gets none here.
        return None;
    }
    let end = scan::element_end(tokens, code)?;
    let cdata: Vec<usize> = (code + 1..end)
        .filter(|&i| tokens[i].kind == Kind::Cdata)
        .collect();

    if let (Some(&first), Some(&last)) = (cdata.first(), cdata.last()) {
        let region = scan::Span::new(tokens[first].span.start, tokens[last].span.end);
        // Several nodes are joined, exactly as extraction reads them.
        let existing: String = cdata
            .iter()
            .map(|&i| String::from_utf8_lossy(tokens[i].inner.of(src)).into_owned())
            .collect();
        return Some((region, existing));
    }

    let region = scan::Span::new(tokens[code].span.end, tokens[end].span.start);
    Some((region, String::from_utf8_lossy(region.of(src)).into_owned()))
}

/// Lay a script out inside its `<code>` element.
///
/// Flush-left is the default because ThingWorx stores the payload verbatim. In compatibility
/// mode, indentation is read from the payload being replaced rather than chosen, so a sync of
/// an unchanged sidecar reproduces the original bytes. Twelve spaces is the fallback for a
/// payload with no indented line to learn from, preserving the established extraction behavior.
///
/// A blank line is written empty rather than as trailing whitespace, which is the one place the
/// indented output is deliberately not a mirror of the input.
pub(crate) fn render_payload(
    existing: &str,
    script: &str,
    newline: &str,
    indent_cdata_payload: bool,
) -> String {
    let normalized_script = super::workspace::lf(script);
    if !indent_cdata_payload {
        let body = normalized_script
            .split('\n')
            .collect::<Vec<&str>>()
            .join(newline);
        return format!("{newline}{body}{newline}");
    }

    let normalized = existing.replace("\r\n", "\n");
    let indent = normalized
        .split('\n')
        .find(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .filter(|i| !i.is_empty())
        .unwrap_or("            ");

    let body = normalized_script
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect::<Vec<String>>()
        .join(newline);
    format!("{newline}{body}{newline}{indent}")
}

/// Whether `text` ends some lines with CRLF and others with LF or a lone CR.
/// Whether a payload ends its lines in more than one way. `\r\r\n` throughout is one way, not a
/// mix: a CRLF export checked out with CRLF conversion holds it, and rewriting it on every sync
/// would make an unchanged script look changed.
fn mixed_line_endings(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut kinds = BTreeSet::new();
    let mut at = 0;
    while at < bytes.len() {
        let ending: &[u8] = match &bytes[at..] {
            [b'\r', b'\r', b'\n', ..] => b"\r\r\n",
            [b'\r', b'\n', ..] => b"\r\n",
            [b'\r', ..] => b"\r",
            [b'\n', ..] => b"\n",
            _ => {
                at += 1;
                continue;
            }
        };
        kinds.insert(ending);
        at += ending.len();
    }
    kinds.len() > 1
}

/// The line ending a piece of text uses, judged by which is more common in it.
///
/// Local rather than document-wide: one CRLF after an XML declaration should not make every
/// rewritten block CRLF, and a CRLF introduced into one block should not change how the next
/// sync treats every other block.
pub(crate) fn newline_of(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    if crlf > lf {
        "\r\n"
    } else {
        "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_written_for_an_empty_code_element_is_kept() {
        let src = entity_with("<code/>");
        for indent in [false, true] {
            let sidecars = with_script(&src, "return 1;");
            let (out, report) = sync(&src, &sidecars, true, indent, false).unwrap();
            assert_eq!(report.changed, ["S"]);
            assert_ne!(out, src);
            assert_eq!(
                sidecar::extract(&out).unwrap().services[0].script(),
                "return 1;"
            );
            // Only the closing `/>` changes: the bytes before it stay as they are.
            let at = src.windows(7).position(|w| w == b"<code/>").unwrap() + 5;
            assert_eq!(out[..at], src[..at]);
            assert_eq!(out[out.len() - src.len() + at + 2..], src[at + 2..]);
            let (again, report) = sync(&out, &sidecars, true, indent, false).unwrap();
            assert_eq!(again, out);
            assert!(report.changed.is_empty());
        }
    }

    #[test]
    fn a_script_with_a_cdata_end_marker_round_trips_through_an_empty_code_element() {
        let src = entity_with("<code/>");
        let script = "let a = \"]]>\";\nreturn a;";
        for indent in [false, true] {
            let sidecars = with_script(&src, script);
            let (out, _) = sync(&src, &sidecars, true, indent, false).unwrap();
            assert_eq!(sidecar::extract(&out).unwrap().services[0].script(), script);
            let (again, report) = sync(&out, &sidecars, true, indent, false).unwrap();
            assert_eq!(again, out);
            assert!(report.changed.is_empty());
        }
    }

    #[test]
    fn an_unchanged_empty_sidecar_leaves_an_empty_code_element_alone() {
        for code in ["<code/>", "<code />"] {
            let src = entity_with(code);
            let sidecars = sidecars_of(&src);
            for (indent, relayout) in [(false, false), (true, false), (true, true)] {
                let (out, report) = sync(&src, &sidecars, true, indent, relayout).unwrap();
                assert_eq!(out, src);
                assert!(report.changed.is_empty(), "{:?}", report.changed);
            }
        }
    }

    #[test]
    fn one_kind_of_line_ending_throughout_is_not_mixed() {
        for text in [
            "a\nb\n",
            "a\r\nb\r\n",
            "a\r\r\nb\r\r\n",
            "a\rb",
            "no ending",
        ] {
            assert!(!mixed_line_endings(text), "{text:?}");
        }
        for text in ["a\r\nb\n", "a\r\r\nb\r\n", "a\nb\r", "a\r\nb\r"] {
            assert!(mixed_line_endings(text), "{text:?}");
        }
    }

    /// A CRLF export checked out with CRLF conversion: every script line ends `\r\r\n`.
    #[test]
    fn an_unedited_cr_cr_lf_script_syncs_back_byte_for_byte() {
        let src = entity_with("<code><![CDATA[let a = 1;\r\r\n\r\r\nreturn a;]]></code>");
        let extraction = sidecar::extract(&src).unwrap();
        let sidecars: BTreeMap<String, _> = extraction
            .services
            .iter()
            .map(|s| (s.name.clone(), s.clone()))
            .collect();
        for indent in [false, true] {
            let (out, report) = sync(&src, &sidecars, true, indent, false).unwrap();
            assert_eq!(out, src);
            assert!(report.changed.is_empty(), "{:?}", report.changed);
        }
    }

    fn entity_with(code: &str) -> Vec<u8> {
        format!(
            "<Entities><Things><Thing name=\"T\"><ThingShape>\
             <ServiceDefinitions><ServiceDefinition name=\"S\" description=\"d\"></ServiceDefinition></ServiceDefinitions>\
             <ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\">\
             <ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row>{code}</Row></Rows>\
             </ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
             </ThingShape></Thing></Things></Entities>"
        )
        .into_bytes()
    }

    fn entity(script: &str) -> Vec<u8> {
        entity_with(&format!(
            "<code><![CDATA[\n{script}\n            ]]></code>"
        ))
    }

    fn override_entity(collection: &str, tag: &str, code: &str, newline: &str) -> Vec<u8> {
        format!(
            "<Entities>{newline}  <{collection}>{newline}    <{tag} name=\"T\">{newline}      <ThingShape>{newline}        <ServiceDefinitions/>{newline}        <ServiceImplementations><ServiceImplementation name=\"O\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code>{code}</code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>{newline}      </ThingShape>{newline}    </{tag}>{newline}  </{collection}>{newline}</Entities>{newline}"
        )
        .into_bytes()
    }

    fn sidecars_of(src: &[u8]) -> BTreeMap<String, ServiceSidecar> {
        sidecar::extract(src)
            .unwrap()
            .services
            .into_iter()
            .map(|s| (s.name.clone(), s))
            .collect()
    }

    fn with_script(src: &[u8], script: &str) -> BTreeMap<String, ServiceSidecar> {
        let mut s = sidecars_of(src);
        *s.get_mut("S").unwrap().script_mut() = script.to_string();
        s
    }

    #[test]
    fn overrides_round_trip_and_sync_in_every_supported_layout() {
        for (collection, tag) in [("Things", "Thing"), ("ThingTemplates", "ThingTemplate")] {
            for newline in ["\n", "\r\n"] {
                for code in [
                    "<![CDATA[\n            first();\n            second();\n            ]]>",
                    "<![CDATA[first(); ]]><![CDATA[second();]]>",
                ] {
                    let src = override_entity(collection, tag, code, newline);
                    let mut sidecars = sidecars_of(&src);
                    assert!(sidecars["O"].is_override());
                    let (unchanged, report) = sync(&src, &sidecars, false, true, false).unwrap();
                    assert_eq!(unchanged, src, "{collection} {newline:?} {code}");
                    assert_eq!(report.unchanged, ["O"]);

                    *sidecars.get_mut("O").unwrap().script_mut() = "next();\n  done();".into();
                    for indent in [false, true] {
                        let (out, report) = sync(&src, &sidecars, false, indent, false).unwrap();
                        assert_eq!(report.changed, ["O"]);
                        assert_eq!(
                            sidecar::extract(&out).unwrap().services[0].script(),
                            "next();\n  done();"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_override_without_a_sidecar_is_left_alone_even_when_removals_are_allowed() {
        // A repository extracted before overrides had sidecars: the defined service has its
        // folder, the override has none. Neither a plain sync nor an allowed removal touches it.
        let src = override_entity(
            "Things",
            "Thing",
            "<![CDATA[keep();]]>",
            "
",
        );
        for allow in [false, true] {
            let (out, report) = sync(&src, &BTreeMap::new(), allow, false, false).unwrap();
            assert_eq!(out, src);
            assert_eq!(report.unextracted_overrides, ["O"]);
            assert!(report.only_in_entity.is_empty());
            assert!(!report.has_structural_change());
        }
    }

    #[test]
    fn an_override_folder_for_a_defined_service_is_refused() {
        let src = entity("            a();");
        let sidecars = BTreeMap::from([(
            "S".to_string(),
            ServiceSidecar {
                name: "S".to_string(),
                kind: ServiceSidecarKind::Override {
                    script: "a();".to_string(),
                },
            },
        )]);
        let error = sync(&src, &sidecars, false, false, false).unwrap_err();
        assert!(error.to_string().contains("S") && error.to_string().contains("definition.xml"));
    }

    #[test]
    fn syncing_unchanged_sidecars_changes_nothing() {
        let src = entity("            var a = 1;\n            result = a;");
        let (out, report) = sync(&src, &sidecars_of(&src), false, true, false).unwrap();
        assert_eq!(out, src, "a no-op sync must be the identity");
        assert_eq!(report.changed, Vec::<String>::new());
        assert_eq!(report.unchanged, vec!["S"]);
    }

    #[test]
    fn a_script_containing_the_cdata_terminator_is_split_not_truncated() {
        // Regression: writing the payload raw closed the section early and truncated the script.
        let src = entity("            a();");
        let (out, _) = sync(
            &src,
            &with_script(&src, "a(); ]]> b();"),
            false,
            true,
            false,
        )
        .unwrap();
        let back = sidecar::extract(&out).unwrap();
        assert_eq!(back.services[0].script(), "a(); ]]> b();");
    }

    #[test]
    fn markup_between_cdata_sections_is_refused_rather_than_dropped() {
        let src =
            entity_with("<code><![CDATA[return ]]><!-- release note --><![CDATA[1;]]></code>");
        // Unchanged, it round-trips untouched.
        let (out, _) = sync(&src, &sidecars_of(&src), false, true, false).unwrap();
        assert_eq!(out, src);
        // Changed, the write would cover both sections and the comment between them.
        let error = sync(&src, &with_script(&src, "return 2;"), false, true, false).unwrap_err();
        assert!(
            matches!(error, SidecarError::MarkupInScript { .. }),
            "{error}"
        );
        // Text between sections is no loss to refuse; whitespace is fine.
        let spaced = entity_with(
            "<code><![CDATA[a();]]>
    <![CDATA[b();]]></code>",
        );
        assert!(sync(&spaced, &with_script(&spaced, "c();"), false, true, false).is_ok());
    }

    #[test]
    fn a_code_element_holding_text_can_still_receive_a_script() {
        // Regression: no CDATA node meant the edit was skipped and the service reported
        // unchanged, so sync was not the inverse of extract.
        let src = entity_with("<code>old();</code>");
        let (out, report) = sync(&src, &with_script(&src, "new();"), false, true, false).unwrap();
        assert_eq!(report.changed, vec!["S"]);
        assert_eq!(
            sidecar::extract(&out).unwrap().services[0].script(),
            "new();"
        );
    }

    #[test]
    fn an_empty_code_element_can_still_receive_a_script() {
        let src = entity_with("<code></code>");
        let (out, report) = sync(&src, &with_script(&src, "fresh();"), false, true, false).unwrap();
        assert_eq!(report.changed, vec!["S"]);
        assert_eq!(
            sidecar::extract(&out).unwrap().services[0].script(),
            "fresh();"
        );
    }

    #[test]
    fn several_cdata_nodes_are_replaced_as_one() {
        let src = entity_with("<code><![CDATA[a();\n]]><![CDATA[b();]]></code>");
        let (out, _) = sync(&src, &with_script(&src, "only();"), false, true, false).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches("<![CDATA[").count(), 1);
        assert!(text.contains("only();"));
    }

    #[test]
    fn one_crlf_elsewhere_does_not_convert_an_lf_payload() {
        // Regression: dominant_newline meant "contains any CRLF", so an XML declaration ending
        // CRLF rewrote every LF payload in the file.
        let mut src = b"<?xml version=\"1.0\"?>\r\n".to_vec();
        src.extend_from_slice(&entity("            a();"));
        let (out, report) = sync(&src, &sidecars_of(&src), false, true, false).unwrap();
        assert_eq!(out, src, "an LF payload must stay LF");
        assert!(report.changed.is_empty());
    }

    fn text_with(code: &str) -> String {
        String::from_utf8(entity_with(code)).unwrap()
    }

    #[test]
    fn a_changed_definition_in_a_crlf_block_is_written_crlf() {
        let src = text_with("<code><![CDATA[\na();\n]]></code>")
            .replace(
                "<ServiceDefinition name=\"S\" description=\"d\"></ServiceDefinition>",
                "<ServiceDefinition name=\"S\" description=\"d\">\r\n</ServiceDefinition>",
            )
            .into_bytes();
        let mut sidecars = sidecars_of(&src);
        *sidecars.get_mut("S").unwrap().definition_mut().unwrap() =
            "<ServiceDefinition name=\"S\" description=\"changed\">\n</ServiceDefinition>".into();
        let (out, report) = sync(&src, &sidecars, false, false, false).unwrap();
        assert_eq!(report.changed, ["S"]);
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("description=\"changed\">\r\n</ServiceDefinition>"),
            "{text}"
        );
    }

    #[test]
    fn a_defined_sidecar_for_an_override_is_refused() {
        // The entity implements S without defining it: an override of an inherited service.
        let src = text_with("<code><![CDATA[\na();\n]]></code>")
            .replace(
                "<ServiceDefinitions><ServiceDefinition name=\"S\" description=\"d\"></ServiceDefinition></ServiceDefinitions>",
                "<ServiceDefinitions></ServiceDefinitions>",
            )
            .into_bytes();
        let mut sidecars = BTreeMap::new();
        sidecars.insert(
            "S".to_string(),
            ServiceSidecar {
                name: "S".into(),
                kind: ServiceSidecarKind::Defined {
                    definition:
                        "<ServiceDefinition name=\"S\" description=\"d\"></ServiceDefinition>"
                            .into(),
                    script: "a();".into(),
                },
            },
        );
        let error = sync(&src, &sidecars, true, false, false).unwrap_err();
        assert!(
            error.to_string().contains("remove definition.xml"),
            "{error}"
        );
    }

    #[test]
    fn a_stray_carriage_return_in_a_payload_is_repaired_and_never_written() {
        // A CRLF-converted script.js whose last line has no newline of its own ends in a lone CR.
        let src = entity_with("<code><![CDATA[\na();\n]]></code>");
        let mut sidecars = sidecars_of(&src);
        *sidecars.get_mut("S").unwrap().script_mut() = crate::core::workspace::lf("a();\r\nb();\r");
        let (out, _) = sync(&src, &sidecars, false, false, false).unwrap();
        assert!(!out.contains(&b'\r'), "{}", String::from_utf8_lossy(&out));

        // A payload a sync wrote that way before is mixed; the same script repairs it.
        let mixed = entity_with("<code><![CDATA[\na();\r\n]]></code>");
        let (repaired, report) = sync(&mixed, &sidecars_of(&mixed), false, false, false).unwrap();
        assert!(!repaired.contains(&b'\r'));
        assert_eq!(report.changed, ["S"]);
        let (again, second) =
            sync(&repaired, &sidecars_of(&repaired), false, false, false).unwrap();
        assert_eq!(again, repaired);
        assert!(second.changed.is_empty());
    }

    #[test]
    fn a_definition_with_its_own_crlf_does_not_oscillate() {
        let src = entity("            a();");
        let mut sidecars = sidecars_of(&src);
        *sidecars.get_mut("S").unwrap().definition_mut().unwrap() =
            "<ServiceDefinition name=\"S\" description=\"d\">\r\n</ServiceDefinition>\n"
                .to_string();
        let (once, _) = sync(&src, &sidecars, false, true, false).unwrap();
        let (twice, second) = sync(&once, &sidecars_of(&once), false, true, false).unwrap();
        assert_eq!(once, twice, "a second sync must change nothing");
        assert!(second.changed.is_empty());
        assert!(
            !String::from_utf8_lossy(&twice).contains("\r\r\n"),
            "no doubled carriage return"
        );
    }

    #[test]
    fn a_never_normalised_payload_is_preserved_unless_relayout_is_requested() {
        // The payload sits flush left while the configured compatibility layout is indented.
        let src = entity_with("<code><![CDATA[\na();\n]]></code>");
        let sidecars = sidecars_of(&src);
        let (untouched, ordinary) = sync(&src, &sidecars, false, true, false).unwrap();
        assert_eq!(untouched, src, "layout alone is not an implicit edit");
        assert!(ordinary.changed.is_empty());

        let (once, first) = sync(&src, &sidecars, false, true, true).unwrap();
        assert_eq!(
            first.changed,
            vec!["S"],
            "relayout is an explicit migration"
        );
        let (twice, second) = sync(&once, &sidecars, false, true, true).unwrap();
        assert_eq!(once, twice);
        assert!(
            second.changed.is_empty(),
            "a second relayout pass must change nothing"
        );
    }

    #[test]
    fn a_sidecar_for_a_sql_service_is_reported_rather_than_dropped() {
        // Regression: the name matched an implementation, so it was neither written nor
        // reported, and the intended edit vanished.
        let src = br#"<Entities><Things><Thing name="T"><ThingShape>
            <ServiceDefinitions></ServiceDefinitions>
            <ServiceImplementations><ServiceImplementation name="Sql" handlerName="SQLCommand">
            <ConfigurationTables><ConfigurationTable name="SQL"><Rows><Row><sql>x</sql></Row></Rows>
            </ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>
            </ThingShape></Thing></Things></Entities>"#;
        let mut sidecars = BTreeMap::new();
        sidecars.insert(
            "Sql".to_string(),
            ServiceSidecar {
                name: "Sql".to_string(),
                kind: ServiceSidecarKind::Defined {
                    definition: "<ServiceDefinition name=\"Sql\"></ServiceDefinition>\n"
                        .to_string(),
                    script: "nope();".to_string(),
                },
            },
        );
        match sync(src, &sidecars, false, true, false) {
            Err(SidecarError::StructuralChange { added, .. }) => assert_eq!(added, vec!["Sql"]),
            other => panic!("expected the stray sidecar to be reported, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_sidecar_will_not_silently_delete_a_service() {
        let src = entity("            var a = 1;");
        let empty = BTreeMap::new();
        match sync(&src, &empty, false, true, false) {
            Err(SidecarError::StructuralChange { removed, .. }) => assert_eq!(removed, vec!["S"]),
            other => panic!("expected a refusal, got {other:?}"),
        }
        let (out, report) = sync(&src, &empty, true, true, false).unwrap();
        assert_eq!(report.only_in_entity, vec!["S"]);
        assert!(sidecar::extract(&out).unwrap().services.is_empty());
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("name=\"S\""), "{text}");
    }

    fn new_service(name: &str, script: &str) -> ServiceSidecar {
        ServiceSidecar {
            name: name.to_string(),
            kind: ServiceSidecarKind::Defined {
                definition: format!(
                    "<ServiceDefinition name=\"{name}\" description=\"new\"></ServiceDefinition>"
                ),
                script: script.to_string(),
            },
        }
    }

    /// What extraction reads back, by name, as (definition, script).
    fn read_back(src: &[u8]) -> BTreeMap<String, (String, String)> {
        sidecars_of(src)
            .into_iter()
            .map(|(name, s)| {
                (
                    name,
                    (
                        s.definition().unwrap().trim_end().to_string(),
                        s.script().to_string(),
                    ),
                )
            })
            .collect()
    }

    #[test]
    fn an_allowed_new_sidecar_adds_the_service_and_the_next_sync_is_a_no_op() {
        let src = entity("            var a = 1;");
        let mut sidecars = sidecars_of(&src);
        sidecars.insert("N".into(), new_service("N", "var n = 2;\nresult = n;"));
        sidecars.insert("M".into(), new_service("M", "a(); ]]> b();"));
        assert!(matches!(
            sync(&src, &sidecars, false, true, false),
            Err(SidecarError::StructuralChange { .. })
        ));

        let (out, report) = sync(&src, &sidecars, true, true, false).unwrap();
        assert_eq!(report.only_in_sidecars, vec!["M", "N"]);
        let back = read_back(&out);
        assert_eq!(back.keys().collect::<Vec<_>>(), ["M", "N", "S"]);
        assert_eq!(back["N"].1, "var n = 2;\nresult = n;");
        assert_eq!(back["M"].1, "a(); ]]> b();");
        assert_eq!(back["N"].0, sidecars["N"].definition().unwrap());
        assert_eq!(back["S"].1, "var a = 1;");
        let (again, report) = sync(&out, &sidecars_of(&out), false, true, false).unwrap();
        assert_eq!(again, out);
        assert!(report.changed.is_empty());

        // Taking the sidecars away again restores the original document exactly.
        let (restored, report) = sync(&out, &sidecars_of(&src), true, true, false).unwrap();
        assert_eq!(report.only_in_entity, vec!["M", "N"]);
        assert_eq!(restored, src);
    }

    #[test]
    fn one_service_can_be_added_while_another_is_removed() {
        let src = entity("            var a = 1;");
        let sidecars = BTreeMap::from([("N".to_string(), new_service("N", "n();"))]);
        let (out, report) = sync(&src, &sidecars, true, false, false).unwrap();
        assert_eq!(report.only_in_sidecars, vec!["N"]);
        assert_eq!(report.only_in_entity, vec!["S"]);
        let back = read_back(&out);
        assert_eq!(back.keys().collect::<Vec<_>>(), ["N"]);
        assert_eq!(back["N"].1, "n();");
    }

    #[test]
    fn a_service_is_added_in_the_documents_own_layout() {
        let src = b"<Entities>\n    <Things>\n        <Thing name=\"T\">\n            <ThingShape>\n                <ServiceDefinitions>\n                    <ServiceDefinition name=\"S\"></ServiceDefinition>\n                </ServiceDefinitions>\n                <ServiceImplementations>\n                    <ServiceImplementation name=\"S\" handlerName=\"Script\">\n                        <ConfigurationTables>\n                            <ConfigurationTable name=\"Script\">\n                                <Rows>\n                                    <Row>\n                                        <code><![CDATA[\ns();\n]]></code>\n                                    </Row>\n                                </Rows>\n                            </ConfigurationTable>\n                        </ConfigurationTables>\n                    </ServiceImplementation>\n                </ServiceImplementations>\n            </ThingShape>\n        </Thing>\n    </Things>\n</Entities>\n";
        let mut sidecars = sidecars_of(src);
        sidecars.insert("N".into(), new_service("N", "n();"));
        let (out, _) = sync(src, &sidecars, true, false, false).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(
            text.contains("                    <ServiceDefinition name=\"N\" description=\"new\"></ServiceDefinition>\n                </ServiceDefinitions>"),
            "{text}"
        );
        assert!(
            text.contains("                    <ServiceImplementation name=\"N\" handlerName=\"Script\">\n                        <ConfigurationTables>"),
            "{text}"
        );
        assert_eq!(read_back(&out)["N"].1, "n();");

        // Several services added at once, their scripts indented, into a document laid out
        // deeper than a new block is built: moving the block re-indents its markup, never the
        // lines inside a script.
        let mut sidecars = sidecars_of(src);
        let first = "if (a) {\n    b();\n}";
        let second = "for (;;) {\n        deep();\n    }\nreturn;";
        sidecars.insert("N".into(), new_service("N", first));
        sidecars.insert("O".into(), new_service("O", second));
        let (out, _) = sync(src, &sidecars, true, false, false).unwrap();
        let back = read_back(&out);
        assert_eq!(back["N"].1, first);
        assert_eq!(back["O"].1, second);
        assert_eq!(back["S"].1, "s();");
    }

    #[test]
    fn a_service_name_that_markup_would_break_is_refused() {
        let src = entity("            var a = 1;");
        let mut sidecars = sidecars_of(&src);
        sidecars.insert("A<B".into(), new_service("A<B", "x();"));
        let error = sync(&src, &sidecars, true, false, false).unwrap_err();
        assert!(
            error.to_string().contains("the name is not a service name"),
            "{error}"
        );
    }

    #[test]
    fn a_new_service_copies_a_script_implementation_never_another_kind() {
        // A SQL service sorts first, but a new script service is modelled on the script one.
        let src = text_with("<code><![CDATA[\na();\n]]></code>")
            .replace(
                "<ServiceImplementations>",
                "<ServiceImplementations><ServiceImplementation name=\"A\" handlerName=\"SQLQuery\"><ConfigurationTables><ConfigurationTable name=\"Query\"><Rows><Row><sql><![CDATA[select 1]]></sql></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>",
            )
            .replace(
                "<ServiceDefinitions>",
                "<ServiceDefinitions><ServiceDefinition name=\"A\" description=\"q\"></ServiceDefinition>",
            )
            .into_bytes();
        let mut sidecars = sidecars_of(&src);
        sidecars.insert("N".into(), new_service("N", "n();"));
        let (out, _) = sync(&src, &sidecars, true, false, false).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("<ServiceImplementation name=\"N\" handlerName=\"Script\">"),
            "{text}"
        );
    }

    #[test]
    fn an_entity_with_no_script_service_gets_one_written_as_composer_writes_it() {
        let src = b"<Entities>\n  <Things>\n    <Thing name=\"T\">\n      <ThingShape>\n        <ServiceDefinitions></ServiceDefinitions>\n        <ServiceImplementations/>\n      </ThingShape>\n    </Thing>\n  </Things>\n</Entities>\n";
        let sidecars = BTreeMap::from([("N".to_string(), new_service("N", "n();\nm();"))]);
        let (out, report) = sync(src, &sidecars, true, false, false).unwrap();
        assert_eq!(report.only_in_sidecars, vec!["N"]);
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(
            text.contains("        <ServiceDefinitions>\n          <ServiceDefinition name=\"N\" description=\"new\"></ServiceDefinition>\n        </ServiceDefinitions>"),
            "{text}"
        );
        assert!(
            text.contains("          <ServiceImplementation description=\"\" handlerName=\"Script\" name=\"N\">\n            <ConfigurationTables>"),
            "{text}"
        );
        assert_eq!(read_back(&out)["N"].1, "n();\nm();");
        let (again, _) = sync(&out, &sidecars_of(&out), false, false, false).unwrap();
        assert_eq!(again, out);
    }

    #[test]
    fn an_entity_with_neither_service_section_gets_both_in_one_insertion() {
        for newline in ["\n", "\r\n"] {
            let src = "<Entities>\n  <Things>\n    <Thing name=\"T\">\n      <ThingShape>\n        <PropertyDefinitions/>\n      </ThingShape>\n    </Thing>\n  </Things>\n</Entities>\n"
                .replace('\n', newline);
            let sidecars = BTreeMap::from([("N".to_string(), new_service("N", "n();"))]);
            let (out, report) = sync(src.as_bytes(), &sidecars, true, false, false).unwrap();
            assert_eq!(report.only_in_sidecars, vec!["N"]);
            let text = String::from_utf8(out.clone()).unwrap();
            assert!(
                text.find("<ServiceDefinitions>").unwrap()
                    < text.find("<ServiceImplementations>").unwrap()
            );
            assert_eq!(read_back(&out)["N"].1, "n();");
            let (again, _) = sync(&out, &sidecars_of(&out), false, false, false).unwrap();
            assert_eq!(again, out);
        }
    }

    #[test]
    fn a_definition_naming_another_service_than_its_folder_is_refused() {
        let src = entity("            var a = 1;");
        let mut sidecars = sidecars_of(&src);
        let mut stray = new_service("M", "m();");
        stray.name = "N".to_string();
        sidecars.insert("N".into(), stray);
        match sync(&src, &sidecars, true, true, false) {
            Err(SidecarError::CannotAdd { name, why }) => {
                assert_eq!(name, "N");
                assert!(why.contains("\"M\""), "{why}");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        let mut broken = new_service("N", "n();");
        *broken.definition_mut().unwrap() = "<Nonsense/>".to_string();
        sidecars.insert("N".into(), broken);
        assert!(matches!(
            sync(&src, &sidecars, true, true, false),
            Err(SidecarError::CannotAdd { .. })
        ));
    }

    #[test]
    fn a_removed_services_run_time_permissions_go_with_it_but_a_propertys_stay() {
        let src = b"<Entities><Things><Thing name=\"T\">\n<RunTimePermissions>\n<Permissions resourceName=\"*\"><ServiceInvoke/></Permissions>\n<Permissions resourceName=\"S\"><ServiceInvoke><Principal isPermitted=\"true\" name=\"Users\" type=\"Group\"/></ServiceInvoke></Permissions>\n<Permissions resourceName=\"P\"><PropertyRead/></Permissions>\n</RunTimePermissions>\n<ThingShape><PropertyDefinitions><PropertyDefinition name=\"P\"/></PropertyDefinitions>\
             <ServiceDefinitions><ServiceDefinition name=\"S\"></ServiceDefinition><ServiceDefinition name=\"P\"></ServiceDefinition></ServiceDefinitions>\
             <ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[s();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>\
             <ServiceImplementation name=\"P\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[p();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
             </ThingShape></Thing></Things></Entities>";
        let (out, report) = sync(src, &BTreeMap::new(), true, true, false).unwrap();
        assert_eq!(report.only_in_entity, vec!["P", "S"]);
        assert_eq!(report.dropped_permissions, vec!["S"]);
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains("resourceName=\"S\""), "{text}");
        assert!(text.contains("resourceName=\"P\""), "{text}");
        assert!(text.contains("resourceName=\"*\""), "{text}");
    }

    #[test]
    fn only_the_entitys_own_run_time_permissions_lose_a_removed_service() {
        let src = b"<Entities><Things><Thing name=\"T\">
<ThingShape><Nested><RunTimePermissions>
<Permissions resourceName=\"S\"><ServiceInvoke/></Permissions>
</RunTimePermissions></Nested>             <ServiceDefinitions><ServiceDefinition name=\"S\"></ServiceDefinition></ServiceDefinitions>             <ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[s();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>             </ThingShape>
<RunTimePermissions>
<Permissions resourceName=\"S\"><ServiceInvoke/></Permissions>
</RunTimePermissions>
</Thing></Things></Entities>";
        let (out, report) = sync(src, &BTreeMap::new(), true, true, false).unwrap();
        assert_eq!(report.dropped_permissions, vec!["S"]);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches("resourceName=\"S\"").count(), 1, "{text}");
        assert!(
            text.contains(
                "<Nested><RunTimePermissions>
<Permissions resourceName=\"S\">"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_definition_sidecar_holding_two_definitions_is_refused() {
        let src = entity("            var a = 1;");
        let mut sidecars = sidecars_of(&src);
        let mut two = new_service("N", "n();");
        two.definition_mut()
            .unwrap()
            .push_str("<ServiceDefinition name=\"Unexpected\"></ServiceDefinition>");
        sidecars.insert("N".into(), two);
        assert!(matches!(
            sync(&src, &sidecars, true, true, false),
            Err(SidecarError::CannotAdd { .. })
        ));
    }

    #[test]
    fn a_sidecar_that_cannot_become_a_new_script_service_is_refused_even_when_allowed() {
        let src = br#"<Entities><Things><Thing name="T"><ThingShape>
            <ServiceDefinitions><ServiceDefinition name="Abstract"></ServiceDefinition></ServiceDefinitions>
            <ServiceImplementations><ServiceImplementation name="Sql" handlerName="SQLCommand">
            <ConfigurationTables><ConfigurationTable name="SQL"><Rows><Row><sql>x</sql></Row></Rows>
            </ConfigurationTable></ConfigurationTables></ServiceImplementation>
            <ServiceImplementation name="Inherited" handlerName="Script">
            <ConfigurationTables><ConfigurationTable name="Script"><Rows><Row><code><![CDATA[i();]]></code></Row></Rows>
            </ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>
            </ThingShape></Thing></Things></Entities>"#;
        for name in ["Sql", "Abstract", "Inherited"] {
            let sidecars = BTreeMap::from([(name.to_string(), new_service(name, "x();"))]);
            match sync(src, &sidecars, true, true, false) {
                Err(SidecarError::CannotAdd { name: refused, .. }) => assert_eq!(refused, name),
                Err(SidecarError::WrongKind { name: refused, .. }) => assert_eq!(refused, name),
                other => panic!("expected {name} to be refused, got {other:?}"),
            }
        }
    }

    #[test]
    fn indented_output_is_unchanged_from_the_legacy_layout() {
        let src = entity("            var a = 1;");
        let (out, report) = sync(
            &src,
            &with_script(&src, "var a = 2;\nvar b = 3;"),
            false,
            true,
            false,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\n            var a = 2;\n            var b = 3;\n"));
        assert_eq!(report.changed, vec!["S"]);
    }

    #[test]
    fn an_edited_flush_script_uses_indented_mode_when_configured() {
        let src = entity_with("<code><![CDATA[\nvar a = 1;\n]]></code>");
        let (out, report) = sync(
            &src,
            &with_script(&src, "var a = 2;\nvar b = 3;"),
            false,
            true,
            false,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\n            var a = 2;\n            var b = 3;\n            "));
        assert_eq!(report.changed, vec!["S"]);
    }

    #[test]
    fn flush_left_output_has_no_indented_script_line_or_trailing_indent() {
        let src = entity("            var a = 1;");
        let (out, report) = sync(
            &src,
            &with_script(&src, "var a = 2;\n    var b = 3;"),
            false,
            false,
            false,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("<code><![CDATA[\nvar a = 2;\n    var b = 3;\n]]></code>"));
        assert!(!text.contains("\n            var a = 2;"));
        assert_eq!(report.changed, vec!["S"]);
    }

    #[test]
    fn switching_layout_modes_only_rewrites_with_relayout() {
        let indented = entity("            var a = 1;\n            result = a;");
        let sidecars = sidecars_of(&indented);

        let (preserved, ordinary) = sync(&indented, &sidecars, false, false, false).unwrap();
        assert_eq!(preserved, indented);
        assert!(ordinary.changed.is_empty());

        let (flush, to_flush) = sync(&indented, &sidecars, false, false, true).unwrap();
        assert_eq!(to_flush.changed, vec!["S"]);
        assert!(String::from_utf8_lossy(&flush).contains("<![CDATA[\nvar a = 1;\nresult = a;\n]]>"));

        let (still_flush, ordinary_switch) = sync(&flush, &sidecars, false, true, false).unwrap();
        assert_eq!(still_flush, flush);
        assert!(ordinary_switch.changed.is_empty());

        let (indented_again, to_indented) = sync(&flush, &sidecars, false, true, true).unwrap();
        assert_eq!(to_indented.changed, vec!["S"]);
        assert_eq!(indented_again, indented);
    }

    #[test]
    fn both_layout_modes_are_idempotent() {
        for (src, indent) in [
            (entity("            var a = 1;"), false),
            (entity_with("<code><![CDATA[\nvar a = 1;\n]]></code>"), true),
        ] {
            let sidecars = sidecars_of(&src);
            let (once, first) = sync(&src, &sidecars, false, indent, true).unwrap();
            assert_eq!(
                first.changed,
                vec!["S"],
                "the opposite layout must be rewritten"
            );
            let (twice, second) = sync(&once, &sidecars, false, indent, true).unwrap();
            assert_eq!(
                twice, once,
                "a second sync in mode {indent} must be byte-identical"
            );
            assert!(
                second.changed.is_empty(),
                "a second sync in mode {indent} must be unchanged"
            );
        }
    }

    #[test]
    fn a_blank_line_is_written_empty_rather_than_as_trailing_whitespace() {
        let src = entity("            a();");
        let (out, _) = sync(&src, &with_script(&src, "a();\n\nb();"), false, true, false).unwrap();
        assert!(String::from_utf8(out)
            .unwrap()
            .contains("a();\n\n            b();"));
    }

    #[test]
    fn a_tab_indented_payload_keeps_its_tabs() {
        let src = entity_with("<code><![CDATA[\n\t\t\ta();\n\t\t\t]]></code>");
        let (out, report) = sync(&src, &with_script(&src, "b();"), false, true, false).unwrap();
        assert!(
            String::from_utf8_lossy(&out).contains("\n\t\t\tb();\n\t\t\t"),
            "tabs are the document's choice, not ours"
        );
        assert_eq!(report.changed, vec!["S"]);
    }

    #[test]
    fn the_line_ending_is_judged_by_which_is_more_common() {
        assert_eq!(newline_of("a\r\nb\r\nc"), "\r\n");
        assert_eq!(newline_of("a\nb\nc\r\n"), "\n");
        assert_eq!(newline_of("no newlines"), "\n");
    }

    #[test]
    fn an_empty_payload_falls_back_to_twelve_spaces() {
        assert_eq!(
            render_payload("", "x();", "\n", true),
            "\n            x();\n            "
        );
    }
}
