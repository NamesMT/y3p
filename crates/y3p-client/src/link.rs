//! Setup links, which a website shows as a QR code.

use y3p_core::{Algorithm, EntryType, base32};
use y3p_import::{Error, Reason, Secret, read_text};

use crate::form::{Form, hue_of};

/// Why there is no form for a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkProblem {
    /// It is something else, or a part of it is missing.
    NoLink,
    /// It opens a vault. The user should not show it around.
    RecoveryKit,
    /// Of Google Authenticator: it can hold several accounts.
    Export,
    /// It counts uses, is for Steam, or has settings that y3p does not know.
    Unsupported,
}

/// The form for a new entry with what one setup link says.
///
/// # Errors
///
/// What is wrong with the link.
pub fn read_setup_link(link: &str) -> Result<Form, LinkProblem> {
    let mut found = read_text(link).map_err(|error| match error {
        Error::RecoveryKit => LinkProblem::RecoveryKit,
        _ => LinkProblem::NoLink,
    })?;
    if found.part.is_some() {
        return Err(LinkProblem::Export);
    }
    let reason = found.refused.first().map(|refused| refused.reason);
    let (1, None) = (found.entries.len(), reason) else {
        return Err(match reason {
            Some(
                Reason::Counter
                | Reason::Steam
                | Reason::UnknownType
                | Reason::Algorithm
                | Reason::Digits
                | Reason::Period,
            ) => LinkProblem::Unsupported,
            _ => LinkProblem::NoLink,
        });
    };
    let item = found.entries.pop().ok_or(LinkProblem::NoLink)?;
    let Secret::Otp(otp) = item.secret else {
        return Err(LinkProblem::NoLink);
    };
    let mut form = Form::new(EntryType::Code);
    let values = &mut form.values;
    values.hue = Some(hue_of(&item.name));
    values.name = item.name;
    values.account = item.account.unwrap_or_default();
    values.secret = Some(base32(&otp.secret));
    values.algorithm = match otp.algorithm {
        y3p_import::Algorithm::Sha1 => Algorithm::Sha1,
        y3p_import::Algorithm::Sha256 => Algorithm::Sha256,
        y3p_import::Algorithm::Sha512 => Algorithm::Sha512,
    };
    (values.digits, values.period) = (otp.digits, otp.period);
    Ok(form)
}
