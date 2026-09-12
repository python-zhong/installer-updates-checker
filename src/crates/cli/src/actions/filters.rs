//! Shared validation of the `--include-ids` / `--exclude-ids` token lists.
//!
//! `check` and `refresh` accept the same token syntax, so the classification
//! lives here instead of in a closure per command, where the two copies could
//! drift apart and report different typos.

use anstream::eprintln;
use colored::Colorize;
use instckr_core::Software;
use instckr_core::check::{channel_list_matches, parse_filter_token};

/// Why a filter token cannot select anything.
#[derive(Debug, PartialEq, Eq)]
enum TokenIssue {
    /// A bare `:` — no id and no channel.
    NoIdOrChannel,
    /// `:stable` — a channel without the id it belongs to.
    NoId,
    /// `vim.vim:` or `vim.vim:stable:beta:` — an empty trailing channel.
    TrailingColon,
    /// `vim.vim::stable` — an empty channel between two separators.
    EmptyChannel,
    /// Well-formed, but nothing in the config matches it.
    NotFound,
}

impl TokenIssue {
    /// Classify one raw token, or `None` when it is usable.
    fn classify(token: &str, softwares: &[Software]) -> Option<Self> {
        let token = token.trim();
        // Empty entries from consecutive commas (e.g. `vim.vim,,other`) are not
        // typos and are documented as silently ignored.
        if token.is_empty() {
            return None;
        }
        if token == ":" {
            return Some(Self::NoIdOrChannel);
        }
        if token.starts_with(':') {
            return Some(Self::NoId);
        }
        if token.ends_with(':') {
            return Some(Self::TrailingColon);
        }
        if token.split(':').skip(1).any(|part| part.trim().is_empty()) {
            return Some(Self::EmptyChannel);
        }

        // Matching mirrors the real filter semantics in `instckr_core::check`:
        // case-insensitive, exact id, `:`-separated channel list.
        let (id, channels) = parse_filter_token(token);
        let matched = softwares.iter().any(|sw| {
            sw.id.eq_ignore_ascii_case(id)
                && channels.is_none_or(|list| {
                    sw.channels
                        .iter()
                        .any(|ch| channel_list_matches(Some(list), &ch.name))
                })
        });
        (!matched).then_some(Self::NotFound)
    }
}

/// Warn about `--include-ids` / `--exclude-ids` tokens that are malformed or
/// select nothing.  `label` names the flag in the message (`include-id` /
/// `exclude-id`), keeping the wording both commands used before.
pub fn warn_unmatched(list: &str, label: &str, softwares: &[Software]) {
    for raw in list.split(',') {
        let token = raw.trim();
        let Some(issue) = TokenIssue::classify(token, softwares) else {
            continue;
        };
        let warning = "Warning".yellow().bold();
        match issue {
            TokenIssue::NoIdOrChannel => {
                eprintln!("  {warning}: ':' has no id or channel, skipped");
            }
            TokenIssue::NoId => {
                eprintln!("  {warning}: \"{token}\" has no id before ':', skipped");
            }
            TokenIssue::TrailingColon => {
                eprintln!("  {warning}: \"{token}\" has trailing ':', skipped");
            }
            TokenIssue::EmptyChannel => {
                eprintln!("  {warning}: \"{token}\" has an empty channel name, skipped");
            }
            TokenIssue::NotFound => {
                eprintln!("{warning}: {label} \"{}\" not found", token.bold());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use instckr_core::Channel;

    fn config() -> Vec<Software> {
        vec![Software {
            id: "vim.vim".into(),
            name: "Vim".into(),
            description: None,
            channels: vec![
                Channel {
                    name: "stable".into(),
                    description: None,
                    sources: Default::default(),
                },
                Channel {
                    name: "beta".into(),
                    description: None,
                    sources: Default::default(),
                },
            ],
            source_configs: Default::default(),
        }]
    }

    #[test]
    fn documented_malformed_tokens_are_flagged() {
        let softwares = config();
        assert_eq!(
            TokenIssue::classify(":", &softwares),
            Some(TokenIssue::NoIdOrChannel)
        );
        assert_eq!(
            TokenIssue::classify(":stable", &softwares),
            Some(TokenIssue::NoId)
        );
        assert_eq!(
            TokenIssue::classify("vim.vim:", &softwares),
            Some(TokenIssue::TrailingColon)
        );
        assert_eq!(
            TokenIssue::classify("vim.vim::stable", &softwares),
            Some(TokenIssue::EmptyChannel)
        );
        assert_eq!(
            TokenIssue::classify("vim.vim:stable:beta:", &softwares),
            Some(TokenIssue::TrailingColon)
        );
    }

    #[test]
    fn matching_is_case_insensitive_and_exact() {
        let softwares = config();
        assert_eq!(TokenIssue::classify("vim.vim", &softwares), None);
        assert_eq!(TokenIssue::classify("VIM.VIM:Stable", &softwares), None);
        assert_eq!(
            TokenIssue::classify("vim.vim:stable:beta", &softwares),
            None
        );
        // Exact match only — no substring and no wildcard.
        assert_eq!(
            TokenIssue::classify("vim", &softwares),
            Some(TokenIssue::NotFound)
        );
        assert_eq!(
            TokenIssue::classify("vim.vim:nightly", &softwares),
            Some(TokenIssue::NotFound)
        );
    }

    #[test]
    fn empty_entries_are_ignored() {
        let softwares = config();
        assert_eq!(TokenIssue::classify("", &softwares), None);
        assert_eq!(TokenIssue::classify("   ", &softwares), None);
    }
}
