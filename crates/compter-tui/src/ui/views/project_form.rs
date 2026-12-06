//! The project form, shared by the Projects tab (new and edit) and the Clients tab (a new
//! project for the opened client)

use crate::ui::form::{Field, Form, ListItem, parse};
use crate::ui::views::client_form;
use compter_core::domain::{
    Billing, Client, ClientDetails, ClientRegion, Currency, Project, state_name,
};
use compter_core::services::ProjectDraft;

const BILLING_OPTIONS: &[&str] = &["Fixed price", "Hourly"];
const HOURLY: usize = 1;

/// Field positions, so building and reading a form agree
mod field {
    use crate::ui::views::client_form;

    pub const NAME: usize = 0;
    pub const CLIENT: usize = 1;
    /// The first of the client's other fields ([`client_form`])
    pub const CLIENT_DETAILS: usize = 2;
    pub const BILLING: usize = CLIENT_DETAILS + client_form::COUNT;
    pub const RATE: usize = BILLING + 1;
}

/// A new project, or `existing` edited with the form filled from it; `currency` is the client's
/// starting currency
pub(crate) fn project_form(
    title: &'static str,
    existing: Option<&Project>,
    currency: Currency,
) -> Form {
    build(
        title,
        existing,
        currency,
        "client or company name · Ctrl-p earlier clients",
    )
}

/// The form itself; `client_hint` names the earlier-clients list only where Ctrl-p opens it
fn build(
    title: &'static str,
    existing: Option<&Project>,
    currency: Currency,
    client_hint: &'static str,
) -> Form {
    let client = ClientDetails {
        currency,
        ..existing.map(Project::client_details).unwrap_or_default()
    };
    let billing = existing.map_or(0, |p| usize::from(p.billing().rate().is_some()));
    let rate = existing
        .and_then(|p| p.billing().rate())
        .map(ToString::to_string)
        .unwrap_or_default();
    let mut fields = vec![
        Field::text("Name", "e.g. Website revamp").with_value(existing.map_or("", Project::name)),
        Field::text("Client", client_hint).with_value(client.name.clone()),
    ];
    fields.extend(client_form::fields(&client));
    fields.extend([
        Field::choice("Billing", BILLING_OPTIONS).with_choice(billing),
        Field::text("Rate / hour", "hourly only, in the currency above").with_value(rate),
    ]);
    Form::new(title, fields)
}

/// A new project for `client`, their name and details filled in and still editable. The Clients
/// tab has no earlier-clients list, so the hint doesn't offer Ctrl-p
pub(crate) fn for_client(client: &Client) -> Form {
    let mut form = build(
        "New project",
        None,
        client.currency(),
        "client or company name",
    );
    fill_client(&mut form, client);
    form
}

/// Fill the project form's client fields in from `client`, billed before
pub(crate) fn fill_client(form: &mut Form, client: &Client) {
    form.set_value(field::CLIENT, client.name());
    client_form::fill(form, field::CLIENT_DETAILS, &client.details());
}

/// A client's row in the earlier-clients picker: the name, and their GSTIN or where they are
pub(crate) fn client_item(client: &Client) -> ListItem {
    let place = match (client.gstin(), client.region()) {
        (Some(gstin), _) => gstin.as_str().to_owned(),
        (None, ClientRegion::India { state: Some(code) }) => state_name(code.as_str())
            .unwrap_or(code.as_str())
            .to_owned(),
        (None, ClientRegion::India { state: None }) => String::new(),
        (None, ClientRegion::Abroad { country }) => country.clone(),
    };
    ListItem::new(client.name(), place)
}

/// What a submitted project form asks for
pub(crate) fn project_draft(form: &Form) -> Result<ProjectDraft, String> {
    use field::{BILLING, CLIENT, CLIENT_DETAILS, NAME, RATE};

    let billing = if form.choice(BILLING) == HOURLY {
        Billing::hourly(parse::money(form.value(RATE))?).map_err(|e| e.to_string())?
    } else {
        Billing::Fixed
    };
    Ok(ProjectDraft {
        name: form.value(NAME).trim().to_owned(),
        client: client_form::read(form, CLIENT_DETAILS, form.value(CLIENT))?,
        billing,
    })
}
