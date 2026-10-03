//! Reading version information back out of the databases and merging it with the
//! local baseline.

use crate::common::RuntimeError;
use crate::data::{Channel, Software, SourceKind, TOMLTable};
use crate::database::SoftwareInfoDB;
use crate::version;

/// A single row of source info in the list/show output.
/// (version_info, last_check, local_version, download_urls, version_type)
pub type SourceInfo = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// Fetch version info, last check time, local version, and version type for a single source.
pub fn fetch_source_info(
    current_db: &SoftwareInfoDB,
    local_db: &SoftwareInfoDB,
    sw: &Software,
    channel_name: &str,
    sk: &SourceKind,
) -> Result<SourceInfo, RuntimeError> {
    let ch = Channel {
        name: channel_name.to_string(),
        description: None,
        sources: Default::default(),
    };
    let current = current_db.fetch_info(sw, &ch, sk)?;
    let local = local_db.fetch_info(sw, &ch, sk)?;
    let version_type = lookup_version_type(sw, channel_name, sk);
    // `lookup_version_type` returns the *effective* type, which for an
    // unannotated source is a heuristic guess. Enforcing a guess would reject
    // perfectly good values (an unannotated source reporting `nightly-9` is
    // otherwise fine), so only an explicitly declared type is validated.
    if let Some(info) = &current
        && has_declared_version_type(sw, channel_name, sk)
    {
        version::validate_version(&info.version_info, &version_type).map_err(|e| {
            RuntimeError::InvalidValue(format!(
                "software '{}', channel '{}', source '{}': {e}",
                sw.id, channel_name, sk
            ))
        })?;
    }
    Ok((
        current.as_ref().map(|i| i.version_info.clone()),
        current.as_ref().map(|i| i.last_check.clone()),
        local.as_ref().map(|i| i.version_info.clone()),
        current
            .as_ref()
            .and_then(|i| i.download_urls.clone())
            .or_else(|| local.as_ref().and_then(|i| i.download_urls.clone())),
        version_type,
    ))
}

/// Look up the user-specified version type for a source.
/// Checks channel-level params first, then software-level, falls back to
/// a source-aware default (winget→dotted, fixed-link w/o extractor→datetime).
pub fn lookup_version_type(sw: &Software, channel_name: &str, sk: &SourceKind) -> String {
    let ch_params = sw
        .channels
        .iter()
        .find(|c| c.name == channel_name)
        .and_then(|c| c.sources.get(sk));
    let sw_params = sw.source_configs.get(sk);

    if let Some(params) = ch_params
        && let Some(toml::Value::String(ty)) = params.get("version-type")
    {
        return ty.clone();
    }
    if let Some(params) = sw_params
        && let Some(toml::Value::String(ty)) = params.get("version-type")
    {
        return ty.clone();
    }

    let mut merged = TOMLTable::new();
    if let Some(p) = sw_params {
        merged.extend(p.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    if let Some(p) = ch_params {
        merged.extend(p.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    version::default_version_type(sk, &merged).to_string()
}

/// Whether this source instance explicitly declares a `version-type`.
///
/// Distinct from [`lookup_version_type`], which substitutes a source-aware
/// heuristic when nothing is declared: the heuristic is what merging and
/// comparison rely on, but it must not be enforced as if the user chose it.
fn has_declared_version_type(sw: &Software, channel_name: &str, sk: &SourceKind) -> bool {
    let ch_params = sw
        .channels
        .iter()
        .find(|c| c.name == channel_name)
        .and_then(|c| c.sources.get(sk));
    let sw_params = sw.source_configs.get(sk);

    [ch_params, sw_params]
        .into_iter()
        .flatten()
        .any(|params| params.get("version-type").is_some())
}

/// Determine whether an update is available using type-aware comparison.
pub fn is_update_available(
    version_info: Option<&str>,
    local_version: Option<&str>,
    version_type: &str,
) -> bool {
    match (version_info, local_version) {
        (Some(v), Some(l)) => version::is_greater(v, l, version_type),
        (Some(_), None) => true,
        (None, _) => false,
    }
}
