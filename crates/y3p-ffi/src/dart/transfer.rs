//! The review of an import, and the warning before a file leaves without encryption.
use super::entries::EntryValues;
use crate::{Problem, state};
use y3p_client::{Here, PlainFormat, Why};

pub fn begin_transfer(vault: String, authenticator: bool) -> Result<i64, Problem> {
    state::begin(state::vault_id(&vault)?, authenticator)
}
pub fn end_transfer(token: i64) -> Result<(), Problem> {
    state::end(token)
}

pub struct Review {
    pub rows: Vec<ImportRow>,
    pub form: Option<EntryValues>,
    pub unread: Vec<String>,
    pub scanned: u32,
    pub count: u32,
    pub locked: usize,
}
pub struct ImportRow {
    pub name: String,
    pub account: Option<String>,
    pub websites: Vec<String>,
    pub omitted: Vec<String>,
    pub lost: usize,
    pub lacks: Vec<String>,
    pub chosen: bool,
    pub refused: bool,
    pub status: String,
    pub other: String,
    pub in_trash: bool,
    pub differences: Vec<String>,
    pub archived: bool,
    pub trashed: bool,
}

fn row(one: y3p_client::Row) -> ImportRow {
    let mut other = String::new();
    let mut in_trash = false;
    let mut differences = Vec::new();
    let status = match one.already {
        Here::No => "New".to_owned(),
        Here::SameName => "SameName".to_owned(),
        Here::Same {
            name,
            in_trash: trash,
            differs,
        } => {
            other = name.to_string();
            in_trash = trash;
            differences = differs;
            "Same".to_owned()
        }
        Here::Repeated { name, differs } => {
            other = name.to_string();
            differences = differs;
            "Repeated".to_owned()
        }
        Here::Refused(Why::Reason(reason)) => format!("{reason:?}"),
        Here::Refused(why) => format!("{why:?}"),
    };
    ImportRow {
        name: one.name.to_string(),
        account: one.account.map(|s| s.to_string()),
        websites: one.websites.iter().map(|s| s.to_string()).collect(),
        omitted: one.left_out.iter().map(|s| s.to_string()).collect(),
        lost: one.lost_versions,
        lacks: one.lacks.iter().map(|v| format!("{v:?}")).collect(),
        chosen: one.is_chosen,
        refused: one.kind.is_none(),
        status,
        other,
        in_trash,
        differences: differences.iter().map(|v| format!("{v:?}")).collect(),
        archived: one.was_archived,
        trashed: one.was_in_trash,
    }
}

pub fn review_import(token: i64) -> Result<Review, Problem> {
    state::review(token)
}
pub(crate) fn reviewed(import: &mut y3p_client::Import, rows: Vec<y3p_client::Row>) -> Review {
    let (parts, count) = import.scanned().unwrap_or_default();
    Review {
        rows: rows.into_iter().map(row).collect(),
        form: import.take_form().map(EntryValues::from_form),
        unread: import.unread().to_vec(),
        scanned: u32::try_from(parts.len()).unwrap_or_default(),
        count,
        locked: import.locked(),
    }
}
pub fn save_import(token: i64, chosen: Vec<u32>) -> Result<usize, Problem> {
    state::add_import(token, &chosen)
}

pub enum ExportKind {
    Json,
    Csv,
    Links,
}
pub struct ExportSummary {
    pub entries: usize,
    pub trash: usize,
    pub codes: usize,
    pub passwords: usize,
    pub omitted_passkeys: usize,
    pub omitted_recovery_codes: usize,
    pub unreadable_passkeys: Vec<String>,
    pub missing: Vec<String>,
    pub unknown: bool,
    pub locked: usize,
}
pub fn prepare_export(
    token: i64,
    password: String,
    kind: ExportKind,
) -> Result<ExportSummary, Problem> {
    let format = match kind {
        ExportKind::Json => PlainFormat::Json,
        ExportKind::Csv => PlainFormat::Csv,
        ExportKind::Links => PlainFormat::Links,
    };
    let parts = state::prepare_plain(token, &password, format)?;
    Ok(ExportSummary {
        entries: parts.entries,
        trash: parts.trash,
        codes: parts.codes,
        passwords: parts.passwords,
        omitted_passkeys: parts.omitted_passkeys,
        omitted_recovery_codes: parts.omitted_recovery_codes,
        unreadable_passkeys: parts
            .unreadable_passkeys
            .iter()
            .map(|s| s.to_string())
            .collect(),
        missing: parts
            .unreadable
            .iter()
            .chain(&parts.left_out)
            .map(|s| s.to_string())
            .collect(),
        unknown: parts.has_unknown,
        locked: parts.locked,
    })
}
