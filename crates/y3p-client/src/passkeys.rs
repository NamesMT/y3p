//! Android requests for passkeys, after the user chose one or agreed to create one.

use y3p_core::{AppCeremony, BrowserCeremony, Ceremony, SiteRequest};

use crate::{browser_origin, covers_rp_id, names_app};

/// Only for a browser the caller knows by package name and certificate. Take the origin and the
/// optional client data hash from that browser. Without a hash the core makes the client data.
/// This handles ordinary RP scope only. A related origin needs separate authorization.
pub fn browser_request<'a>(
    mut page: Ceremony<'a>,
    client_data_hash: Option<&'a [u8; 32]>,
) -> Option<SiteRequest<'a>> {
    page.origin = browser_origin(page.origin)?;
    if !covers_rp_id(page.rp_id, page.origin) {
        return None;
    }
    let Some(client_data_hash) = client_data_hash else {
        if let Some(top) = page.top_origin {
            page.top_origin = Some(browser_origin(top)?);
        }
        return Some((&page).into());
    };
    if page.top_origin.is_some() {
        return None;
    }
    Some(SiteRequest::known_browser(BrowserCeremony {
        rp_id: page.rp_id,
        origin: page.origin,
        client_data_hash,
        open_vault_verifies: page.open_vault_verifies,
        backed_up: page.backed_up,
        prf: page.prf,
    }))
}

/// Take the package, signing certificate and signing history (including the current certificate)
/// from Android. The caller must fetch the document for this exact RP ID as in [`names_app`].
pub fn app_request<'a>(
    app: AppCeremony<'a>,
    package: &str,
    certificates: &[[u8; 32]],
    document: &[u8],
) -> Option<SiteRequest<'a>> {
    let login = "delegate_permission/common.get_login_creds";
    (certificates.contains(app.certificate) && names_app(document, login, package, certificates))
        .then(|| SiteRequest::linked_app(app))
}
